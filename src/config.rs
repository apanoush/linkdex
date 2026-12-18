use directories::ProjectDirs;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::Deserialize;
use shellexpand;
use std::path::Path;
use std::{env::VarError, fs, io, path::PathBuf};
use thiserror::Error;
use toml;

/// Starter configuration written by `linkdex init`.
pub const DEFAULT_CONFIG: &str = include_str!("../defaults/config.toml");

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Directory not found: {0}")]
    DirectoryNotFound(String),
    #[error("File not found: {0}")]
    FileNotFound(String),
    #[error("Config file already exists: {0}")]
    ConfigAlreadyExists(String),
    #[error("ProjectDirs error")]
    ProjectDirsError,
    #[error("IOError: {0}")]
    IOError(#[from] io::Error),
    #[error("TOMLError: {0}")]
    TOMLError(#[from] toml::de::Error),
    #[error("EnvVariableError: {0}")]
    EnvVariableError(#[from] shellexpand::LookupError<VarError>),
    #[error("Config file not found: {0}")]
    ConfigFileNotFound(String),
    #[error("Skip pattern error: {0}")]
    SkipPattern(#[from] ignore::Error),
}

pub struct Config {
    pub paths: Paths,
    pub skip: Skip,
}

#[derive(Deserialize)]
struct TOMLConfig {
    paths: TOMLPaths,
    #[serde(default)]
    skip: TOMLSkip,
}

#[derive(Deserialize)]
pub struct TOMLPaths {
    root: String,
    database: String,
}

#[derive(Deserialize, Default)]
struct TOMLSkip {
    #[serde(default)]
    patterns: Vec<String>,
}

pub struct Paths {
    pub root: PathBuf,
    pub database: PathBuf,
}

pub struct Skip {
    matcher: Option<Gitignore>,
}

impl Config {
    pub fn from_config_file() -> Result<Self, ConfigError> {
        let config_path = config_file_path()?;

        if !config_path.is_file() {
            return Err(ConfigError::ConfigFileNotFound(
                config_path.to_string_lossy().to_string(),
            ));
        }

        let tc: TOMLConfig = {
            let conf_str = fs::read_to_string(config_path)?;
            toml::from_str::<TOMLConfig>(&conf_str)?
        };

        let paths = Paths::default(tc.paths)?;
        let skip = Skip::from_config(tc.skip, &paths.root)?;

        Ok(Self { paths, skip })
    }
}

/// Path of the user's `config.toml` under the project's XDG config dir.
pub fn config_file_path() -> Result<PathBuf, ConfigError> {
    Ok(ProjectDirs::from("net", "apanoush", "linkdex")
        .ok_or(ConfigError::ProjectDirsError)?
        .config_dir()
        .join("config.toml"))
}

/// Write the embedded starter config, refusing to overwrite an existing file.
pub fn init_config() -> Result<PathBuf, ConfigError> {
    let path = config_file_path()?;
    if path.exists() {
        return Err(ConfigError::ConfigAlreadyExists(
            path.to_string_lossy().to_string(),
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, DEFAULT_CONFIG)?;
    Ok(path)
}

impl Paths {
    pub fn default(tp: TOMLPaths) -> Result<Self, ConfigError> {
        let root_path = PathBuf::from(shellexpand::env(&tp.root)?.as_ref());
        let database_path = PathBuf::from(shellexpand::env(&tp.database)?.as_ref());

        Ok(Self {
            root: root_path,
            database: database_path,
        })
    }
}

impl Skip {
    fn from_config(tp: TOMLSkip, root: &Path) -> Result<Self, ConfigError> {
        if tp.patterns.is_empty() {
            return Ok(Self { matcher: None });
        }

        let mut builder = GitignoreBuilder::new(root);
        for pattern in &tp.patterns {
            builder.add_line(None, pattern)?;
        }
        let matcher = builder.build()?;

        Ok(Self {
            matcher: Some(matcher),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.matcher.is_none()
    }

    pub fn matches(&self, rel_path: &Path, is_dir: bool) -> bool {
        match &self.matcher {
            Some(matcher) => matches!(matcher.matched(rel_path, is_dir), ignore::Match::Ignore(_)),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn embedded_default_config_parses_and_validates() {
        let tc: TOMLConfig = toml::from_str(DEFAULT_CONFIG).unwrap();
        assert!(!tc.paths.root.trim().is_empty());
        assert!(!tc.paths.database.trim().is_empty());

        let expanded_root = shellexpand::env_with_context_no_errors(&tc.paths.root, |var| {
            (var == "HOME").then(|| "/home/test".to_string())
        });
        assert_eq!(expanded_root, "/home/test/data");

        let expanded_db = shellexpand::env_with_context_no_errors(&tc.paths.database, |var| {
            (var == "HOME").then(|| "/home/test".to_string())
        });
        assert_eq!(expanded_db, "/home/test/.local/share/linkdex/symlinks.db");

        let skip = Skip::from_config(tc.skip, Path::new("/tmp")).unwrap();
        assert!(!skip.is_empty());
        for rel in [".venv", "project/target", "node_modules"] {
            assert!(skip.matches(Path::new(rel), true), "{rel} should match");
        }
    }

    #[test]
    fn empty_patterns_match_nothing() {
        let skip = Skip::from_config(TOMLSkip::default(), Path::new("/tmp")).unwrap();
        assert!(skip.is_empty());
        assert!(!skip.matches(Path::new(".venv"), true));
    }

    #[test]
    fn basename_patterns_match_at_any_depth() {
        let skip = Skip::from_config(
            TOMLSkip {
                patterns: vec![".venv".into(), "target".into(), "node_modules".into()],
            },
            Path::new("/tmp"),
        )
        .unwrap();

        for rel in [".venv", "a/.venv", "a/b/target", "node_modules"] {
            assert!(skip.matches(Path::new(rel), true), "{rel} should match");
        }
        for rel in ["src/main.rs", "a/venv", "Target", "node_modules/x/y"] {
            assert!(
                !skip.matches(Path::new(rel), true),
                "{rel} should not match"
            );
        }
    }

    #[test]
    fn leading_slash_anchors_to_root() {
        let skip = Skip::from_config(
            TOMLSkip {
                patterns: vec!["/target".into()],
            },
            Path::new("/tmp"),
        )
        .unwrap();

        assert!(skip.matches(Path::new("target"), true));
        assert!(!skip.matches(Path::new("a/target"), true));
    }
}
