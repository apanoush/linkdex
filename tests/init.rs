use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use linkdex::database::Database;

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new() -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("linkdex_init_test_{}_{}", std::process::id(), n));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn config_path(&self) -> PathBuf {
        self.path.join("xdg").join("linkdex").join("config.toml")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_linkdex"))
            .args(args)
            .env("XDG_CONFIG_HOME", self.path.join("xdg"))
            .env("XDG_DATA_HOME", self.path.join("data"))
            .env("HOME", self.path.join("home"))
            .output()
            .unwrap()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_success(out: &Output) {
    assert!(
        out.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn read_paths(d: &TestDir) -> (PathBuf, PathBuf) {
    let text = fs::read_to_string(d.config_path()).unwrap();
    let value: toml::Value = toml::from_str(&text).unwrap();
    let paths = value["paths"].as_table().unwrap();
    let root = PathBuf::from(paths["root"].as_str().unwrap());
    let database = PathBuf::from(paths["database"].as_str().unwrap());
    assert!(root.is_absolute(), "root should be absolute: {root:?}");
    assert!(
        database.is_absolute(),
        "database should be absolute: {database:?}"
    );
    (root, database)
}

#[test]
fn init_writes_parseable_starter_config() {
    let d = TestDir::new();

    let out = d.run(&["init"]);
    assert_success(&out);

    let config_path = d.config_path();
    assert!(config_path.is_file());
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(&config_path.display().to_string()),
        "stdout should mention the written path"
    );

    let text = fs::read_to_string(&config_path).unwrap();
    let value: toml::Value = toml::from_str(&text).unwrap();
    let patterns = value["skip"]["patterns"].as_array().unwrap();
    assert!(!patterns.is_empty());

    let (root, database) = read_paths(&d);
    assert_eq!(root.file_name().unwrap(), "data");
    assert_eq!(database.file_name().unwrap(), "symlinks.db");
}

#[test]
fn init_refuses_to_overwrite_existing_config() {
    let d = TestDir::new();
    let config_path = d.config_path();
    fs::create_dir_all(config_path.parent().unwrap()).unwrap();
    fs::write(&config_path, "existing = true\n").unwrap();

    let out = d.run(&["init"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already exists"));
    assert_eq!(
        fs::read_to_string(&config_path).unwrap(),
        "existing = true\n"
    );
}

#[test]
fn init_then_sync_uses_generated_config() {
    let d = TestDir::new();

    assert_success(&d.run(&["init"]));
    let (root, database) = read_paths(&d);
    fs::create_dir_all(&root).unwrap();
    let target = root.join("target.txt");
    fs::write(&target, "").unwrap();
    symlink(&target, root.join("link")).unwrap();

    let out = d.run(&["sync"]);
    assert_success(&out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Imported ") && stdout.contains("symlinks"));
    assert!(database.is_file());

    let db = Database::new(&database).unwrap();
    assert_eq!(db.count().unwrap(), 1);
    let rec = db.find_by_path(Path::new("link")).unwrap().unwrap();
    assert_eq!(rec.path, PathBuf::from("link"));
    assert_eq!(rec.target, PathBuf::from("target.txt"));
    assert!(!rec.broken);
}
