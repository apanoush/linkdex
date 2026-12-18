use directories::{ProjectDirs, UserDirs};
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
    #[error("Home directory not found")]
    HomeDirNotFound,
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

/// Escape a value for a TOML basic string.
fn escape_toml_string(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() => escaped.push_str(&format!("\\u{:04X}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    escaped
}

/// Render the embedded starter config with platform-specific default paths.
pub fn render_default_config(root: &Path, database: &Path) -> String {
    let root = escape_toml_string(&root.to_string_lossy());
    let database = escape_toml_string(&database.to_string_lossy());
    let paths = format!("[paths]\nroot = \"{root}\"\ndatabase = \"{database}\"");
    DEFAULT_CONFIG.replacen("[paths]", &paths, 1)
}

fn default_paths() -> Result<(PathBuf, PathBuf), ConfigError> {
    let home = UserDirs::new().ok_or(ConfigError::HomeDirNotFound)?;
    let root = home.home_dir().join("data");
    let database = ProjectDirs::from("net", "apanoush", "linkdex")
        .ok_or(ConfigError::ProjectDirsError)?
        .data_local_dir()
        .join("symlinks.db");
    Ok((root, database))
}

/// Write the embedded starter config, refusing to overwrite an existing file.
pub fn init_config() -> Result<PathBuf, ConfigError> {
    let path = config_file_path()?;
    if path.exists() {
        return Err(ConfigError::ConfigAlreadyExists(
            path.to_string_lossy().to_string(),
        ));
    }
    let (root, database) = default_paths()?;
    let config = render_default_config(&root, &database);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, config)?;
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
    fn embedded_default_config_renders_and_validates() {
        let rendered = render_default_config(
            Path::new("/home/test/data"),
            Path::new("/home/test/.local/share/linkdex/symlinks.db"),
        );
        let tc: TOMLConfig = toml::from_str(&rendered).unwrap();
        assert_eq!(tc.paths.root, "/home/test/data");
        assert_eq!(
            tc.paths.database,
            "/home/test/.local/share/linkdex/symlinks.db"
        );

        let skip = Skip::from_config(tc.skip, Path::new("/tmp")).unwrap();
        assert!(!skip.is_empty());
        for rel in [".venv", "project/target", "node_modules"] {
            assert!(skip.matches(Path::new(rel), true), "{rel} should match");
        }
    }

    #[test]
    fn rendered_default_config_escapes_windows_paths() {
        let rendered = render_default_config(
            Path::new(r"C:\Users\Alice\data"),
            Path::new(r"C:\Users\Alice\AppData\Local\apanoush\linkdex\data\symlinks.db"),
        );
        assert!(rendered.contains(r#"root = "C:\\Users\\Alice\\data""#));

        let tc: TOMLConfig = toml::from_str(&rendered).unwrap();
        assert_eq!(tc.paths.root, r"C:\Users\Alice\data");
        assert_eq!(
            tc.paths.database,
            r"C:\Users\Alice\AppData\Local\apanoush\linkdex\data\symlinks.db"
        );
    }

    #[test]
    fn escape_toml_string_handles_special_characters() {
        assert_eq!(escape_toml_string("C:\\a\"b\nc\td"), "C:\\\\a\\\"b\\nc\\td");
        assert_eq!(escape_toml_string("a\rb\u{1}"), "a\\rb\\u0001");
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

    #[test]
    fn negated_pattern_keeps_whitelisted_path() {
        let skip = Skip::from_config(
            TOMLSkip {
                patterns: vec!["*.tmp".into(), "!keep.tmp".into()],
            },
            Path::new("/tmp"),
        )
        .unwrap();

        assert!(skip.matches(Path::new("scratch.tmp"), false));
        assert!(skip.matches(Path::new("nested/scratch.tmp"), false));
        assert!(!skip.matches(Path::new("keep.tmp"), false));
        assert!(!skip.matches(Path::new("nested/keep.tmp"), false));
    }

    #[test]
    fn double_star_matches_across_directories() {
        let skip = Skip::from_config(
            TOMLSkip {
                patterns: vec!["cache/**".into()],
            },
            Path::new("/tmp"),
        )
        .unwrap();

        assert!(skip.matches(Path::new("cache/a/b"), false));
        assert!(!skip.matches(Path::new("cachex/a"), false));
    }
}
