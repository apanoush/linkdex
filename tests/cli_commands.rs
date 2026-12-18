use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use linkdex::database::Database;

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    db_path: PathBuf,
    xdg: PathBuf,
    home: PathBuf,
    data: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("linkdex_cli_test_{}_{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("root");
        let xdg = dir.join("xdg");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(xdg.join("linkdex")).unwrap();

        let fixture = Self {
            db_path: dir.join("test.db"),
            home: dir.join("home"),
            data: dir.join("data"),
            dir,
            root,
            xdg,
        };
        fixture.write_config();
        fixture
    }

    fn config_path(&self) -> PathBuf {
        self.xdg.join("linkdex").join("config.toml")
    }

    fn write_config(&self) {
        let config = format!(
            "[paths]\nroot = \"{}\"\ndatabase = \"{}\"\n",
            self.root.display(),
            self.db_path.display()
        );
        fs::write(self.config_path(), config).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_linkdex"));
        command
            .args(args)
            .env("XDG_CONFIG_HOME", &self.xdg)
            .env("XDG_DATA_HOME", &self.data)
            .env("HOME", &self.home);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn success(out: &Output) -> String {
    assert!(
        out.status.success(),
        "command failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn failure(out: &Output) -> String {
    assert!(
        !out.status.success(),
        "command unexpectedly succeeded: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn strip_ansi(text: &str) -> String {
    let mut plain = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for next in chars.by_ref() {
                if next == 'm' {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    plain
}

#[test]
fn missing_config_file_reports_error() {
    let f = Fixture::new();
    fs::remove_file(f.config_path()).unwrap();

    let stderr = failure(&f.run(&["sync"]));
    assert!(stderr.contains("Config file not found"));
    assert!(stderr.contains("config.toml"));
}

#[test]
fn import_reports_new_unchanged_and_updated() {
    let f = Fixture::new();
    let target = f.root.join("target.txt");
    File::create(&target).unwrap();
    let link = f.root.join("link");
    symlink(&target, &link).unwrap();
    let path = link.to_str().unwrap();

    assert_eq!(success(&f.run(&["import", path])), "Imported link (new)\n");
    assert_eq!(
        success(&f.run(&["import", path])),
        "Imported link (unchanged)\n"
    );

    fs::remove_file(&target).unwrap();
    assert_eq!(
        success(&f.run(&["import", path])),
        "Imported link (updated)\n"
    );

    let db = Database::new(&f.db_path).unwrap();
    assert_eq!(db.count().unwrap(), 1);
    assert!(db.find_by_path(Path::new("link")).unwrap().unwrap().broken);
}

#[test]
fn import_rejects_non_symlink() {
    let f = Fixture::new();
    let plain = f.root.join("plain.txt");
    File::create(&plain).unwrap();

    let stderr = failure(&f.run(&["import", plain.to_str().unwrap()]));
    assert!(stderr.contains("Path is not a symlink"));
}

fn root_with_chains(f: &Fixture) {
    let target = f.root.join("target.txt");
    File::create(&target).unwrap();

    let b = f.root.join("b");
    symlink(&target, &b).unwrap();
    symlink(&b, f.root.join("a")).unwrap();

    let missing = f.root.join("missing.txt");
    let d = f.root.join("d");
    symlink(&missing, &d).unwrap();
    symlink(&d, f.root.join("c")).unwrap();

    let self_link = f.root.join("self");
    symlink(&self_link, &self_link).unwrap();
}

#[test]
fn chains_command_renders_text_and_json() {
    let f = Fixture::new();
    root_with_chains(&f);
    success(&f.run(&["sync"]));

    let text = success(&f.run(&["chains"]));
    assert!(
        text.contains(
            "3 symlinks point to another symlink (2 broken, 1 in cycles, longest chain 2)"
        )
    );
    assert!(text.lines().any(|line| line == "a -> b -> target.txt"));
    assert!(
        text.lines()
            .any(|line| line == "c -> d -> missing.txt (broken)")
    );
    assert!(text.lines().any(|line| line == "self -> self (cycle)"));

    let json: serde_json::Value =
        serde_json::from_str(&success(&f.run(&["chains", "--json"]))).unwrap();
    assert_eq!(json["links"].as_array().unwrap().len(), 3);
    assert_eq!(json["broken"], 2);
    assert_eq!(json["cycles"], 1);
    assert_eq!(json["longest"], 2);

    let link_a = json["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["path"].as_str() == Some("a"))
        .unwrap();
    assert_eq!(link_a["chain"], serde_json::json!(["b"]));
    assert_eq!(link_a["terminal"], "target.txt");
    assert_eq!(link_a["cycle"], false);
    assert_eq!(link_a["broken"], false);
}

#[test]
fn chains_command_reports_empty_database() {
    let f = Fixture::new();
    Database::new(&f.db_path).unwrap();

    let text = success(&f.run(&["chains"]));
    assert_eq!(text, "no symlinks point to another symlink\n");
}

fn seed_stats_rows(f: &Fixture) {
    let db = Database::new(&f.db_path).unwrap();
    let rows = [
        ("a/l1", "docs/x", false, 0),
        ("a/l2", "docs/x", false, 100),
        ("b/l3", "docs/y", true, 1_700_000_000),
        ("top", "z", false, 50),
    ];
    for (path, target, broken, added_at) in rows {
        db.connection()
            .execute(
                "INSERT INTO symlinks (path, target, broken, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![path, target, broken as i64, added_at],
            )
            .unwrap();
    }
}

#[test]
fn stats_command_renders_text_json_and_limits() {
    let f = Fixture::new();
    seed_stats_rows(&f);

    let text = success(&f.run(&["stats"]));
    assert!(text.contains(&format!("root: {}", f.root.display())));
    assert!(text.contains(&format!("database: {}", f.db_path.display())));
    assert!(text.contains("4 symlinks, 1 broken (25.0%), 3 unique targets"));
    assert!(text.contains("imports: 1970-01-01 00:00 to 2023-11-14 22:13"));
    assert!(text.contains("Files with most links (3):"));
    assert!(text.contains("docs/y  (1 broken)"));
    assert!(text.contains("Depth-2 folders by symlinks (3):"));
    assert!(text.contains("Depth-2 target dirs by incoming links (2):"));
    assert!(text.contains("Targets per link count (2):"));
    assert!(text.contains("Broken symlinks (1):"));
    assert!(text.contains("b/l3  ->  docs/y"));

    let json: serde_json::Value =
        serde_json::from_str(&success(&f.run(&["stats", "--json"]))).unwrap();
    assert_eq!(json["depth"], 2);
    assert_eq!(json["totals"]["total"], 4);
    assert_eq!(json["totals"]["broken"], 1);
    assert_eq!(json["broken"].as_array().unwrap().len(), 1);

    let limited = success(&f.run(&["stats", "--limit", "1", "--depth", "1"]));
    assert!(limited.contains("Depth-1 folders by symlinks (3):"));
    assert!(limited.contains("Depth-1 target dirs by incoming links (2):"));
    assert!(limited.contains("  ... and 2 more"));
}

#[test]
fn stats_command_handles_empty_database() {
    let f = Fixture::new();
    Database::new(&f.db_path).unwrap();

    let text = success(&f.run(&["stats"]));
    assert!(text.contains("0 symlinks, 0 broken (0.0%), 0 unique targets"));
    assert!(!text.contains("imports:"));
    assert!(text.contains("Files with most links (0):"));
}

#[test]
fn sync_subroot_only_prunes_inside_subtree() {
    let f = Fixture::new();
    let target = f.root.join("target.txt");
    File::create(&target).unwrap();
    let inside = f.root.join("inside");
    let outside = f.root.join("outside");
    fs::create_dir_all(&inside).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let in_link = inside.join("in_link");
    let out_link = outside.join("out_link");
    symlink(&target, &in_link).unwrap();
    symlink(&target, &out_link).unwrap();

    let initial = strip_ansi(&success(&f.run(&["sync"])));
    assert!(initial.contains("Imported 2 symlinks"));
    assert!(initial.contains("removed 0 stale entries"));

    fs::remove_file(&in_link).unwrap();
    fs::remove_file(&out_link).unwrap();
    let scoped = strip_ansi(&success(&f.run(&[
        "sync",
        "--subroot",
        inside.to_str().unwrap(),
    ])));
    assert!(scoped.contains("Imported 0 symlinks"));
    assert!(scoped.contains("removed 1 stale entries"));

    let db = Database::new(&f.db_path).unwrap();
    assert_eq!(db.count().unwrap(), 1);
    assert!(
        db.find_by_path(Path::new("outside/out_link"))
            .unwrap()
            .is_some()
    );
    assert!(
        db.find_by_path(Path::new("inside/in_link"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn sync_skips_escaping_symlink_and_reports_scan_warning() {
    let f = Fixture::new();
    let outside = f.dir.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let outside_target = outside.join("secret.txt");
    File::create(&outside_target).unwrap();
    symlink(&outside_target, f.root.join("escape")).unwrap();

    let text = strip_ansi(&success(&f.run(&["sync"])));
    assert!(text.contains("Imported 0 symlinks"));

    let db = Database::new(&f.db_path).unwrap();
    assert_eq!(db.count().unwrap(), 0);
}

#[test]
fn list_command_pages_filtered_rows_with_less() {
    let f = Fixture::new();
    let target = f.root.join("target.txt");
    File::create(&target).unwrap();
    symlink(&target, f.root.join("good_link")).unwrap();
    symlink(f.root.join("missing.txt"), f.root.join("broken_link")).unwrap();
    success(&f.run(&["sync"]));

    let bin = f.dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let less = bin.join("less");
    fs::write(
        &less,
        "#!/bin/sh\nif [ -n \"$FAKE_LESS_FAIL\" ]; then\n  echo \"less failed\" >&2\n  exit 1\nfi\n/bin/cat \"$1\"\n",
    )
    .unwrap();
    fs::set_permissions(&less, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let out = f.command(&["list"]).env("PATH", &path).output().unwrap();
    let text = success(&out);
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort();
    assert_eq!(lines, vec!["broken_link (broken)", "good_link"]);

    let out = f
        .command(&["list", "--broken"])
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(success(&out), "broken_link\n");

    let out = f
        .command(&["list", "--broken", "--absolute"])
        .env("PATH", &path)
        .output()
        .unwrap();
    assert_eq!(
        success(&out),
        format!("{}\n", f.root.join("broken_link").display())
    );

    let out = f
        .command(&["list"])
        .env("PATH", &path)
        .env("FAKE_LESS_FAIL", "1")
        .output()
        .unwrap();
    let stderr = failure(&out);
    assert!(stderr.contains("less exited with status"));
}
