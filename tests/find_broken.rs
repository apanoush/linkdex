use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use linkdex::database::Database;
use linkdex::walker::Walker;

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    xdg: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("linkdex_find_test_{}_{}", std::process::id(), n));
        fs::create_dir_all(&dir).unwrap();
        let root = dir.join("root");
        let xdg = dir.join("xdg");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(xdg.join("linkdex")).unwrap();

        let target = root.join("target.txt");
        File::create(&target).unwrap();
        symlink(&target, root.join("good_link")).unwrap();
        symlink(root.join("missing.txt"), root.join("broken_link")).unwrap();
        symlink(
            root.join("missing.txt"),
            root.join("sub").join("broken_sub_link"),
        )
        .unwrap();

        let db_path = dir.join("test.db");
        let db = Database::new(&db_path).unwrap();
        let found = Walker::new(root.clone(), None)
            .unwrap()
            .search_symlinks()
            .unwrap();
        db.import_many(&found).unwrap();

        let config = format!(
            "[paths]\nroot = \"{}\"\ndatabase = \"{}\"\n",
            root.display(),
            db_path.display()
        );
        fs::write(xdg.join("linkdex").join("config.toml"), config).unwrap();

        Self { dir, root, xdg }
    }

    fn find(&self, args: &[&str]) -> String {
        let out = self.run_find(args);
        assert!(
            out.status.success(),
            "find failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn run_find(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_linkdex"))
            .arg("find")
            .args(args)
            .env("XDG_CONFIG_HOME", &self.xdg)
            .output()
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn find_lists_all_matches_and_filters_broken() {
    let f = Fixture::new();
    let missing = f.root.join("missing.txt");
    let missing = missing.to_str().unwrap();
    let broken_only = f.root.join("broken_link").display().to_string();

    assert_eq!(
        f.find(&[missing]),
        "broken_link (broken)\nsub/broken_sub_link (broken)\n"
    );
    assert_eq!(
        f.find(&[missing, "--broken"]),
        "broken_link\nsub/broken_sub_link\n"
    );
    assert_eq!(
        f.find(&[missing, "--broken", "--absolute"]),
        format!(
            "{broken_only}\n{}\n",
            f.root.join("sub/broken_sub_link").display()
        )
    );
    assert_eq!(
        f.find(&[missing, "--absolute"]),
        format!(
            "{broken_only} (broken)\n{} (broken)\n",
            f.root.join("sub/broken_sub_link").display()
        )
    );
}

#[test]
fn find_broken_reports_when_only_good_matches_exist() {
    let f = Fixture::new();
    let target = f.root.join("target.txt");
    let target = target.to_str().unwrap();

    assert_eq!(f.find(&[target]), "good_link\n");
    assert_eq!(
        f.find(&[target, "--broken"]),
        "no broken symlinks found for target target.txt\n"
    );
}

#[test]
fn find_without_matches_keeps_existing_message() {
    let f = Fixture::new();
    let absent = f.root.join("absent.txt");
    let absent = absent.to_str().unwrap();

    assert_eq!(
        f.find(&[absent]),
        "no symlinks found for target absent.txt\n"
    );
    assert_eq!(
        f.find(&[absent, "--broken"]),
        "no broken symlinks found for target absent.txt\n"
    );
}
