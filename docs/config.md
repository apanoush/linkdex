# Configuration

`linkdex` reads one TOML file at startup for every command except `init`, which
writes the starter file instead. On Linux it lives at
`~/.config/linkdex/config.toml`, derived from
`directories::ProjectDirs::from("net", "apanoush", "linkdex")`
(`src/config.rs` lines 93-98); the `directories` crate also honors `XDG_CONFIG_HOME`.
Run `linkdex init` to render the embedded `defaults/config.toml` template
(`src/config.rs` lines 10-11) with platform-specific paths (`src/config.rs`
lines 117-150); it creates missing parent directories and refuses to overwrite
an existing file. The file is required for other commands: a missing file
aborts with `ConfigFileNotFound` (`src/config.rs` lines 74-78).

## Keys

| Key | Required | Type | Default | Meaning |
| --- | --- | --- | --- | --- |
| `paths.root` | yes | string | none | Root directory to scan. Must exist and be a directory for `sync` (`src/walker.rs` lines 34-36). |
| `paths.database` | yes | string | none | SQLite file used for analytics. Created by SQLite when absent (`src/database.rs` lines 47-54). |
| `skip.patterns` | no | array of strings | `[]` | Gitignore-style patterns excluded from the scan (`src/config.rs` lines 165-179). |

Unknown keys are ignored by the deserializer. Both path keys stay required;
`linkdex init` fills them using `directories` (`src/config.rs` lines 125-133):
`paths.root` is the user's home directory joined with `data`, and
`paths.database` is `ProjectDirs::data_local_dir()` joined with `symlinks.db`.
On Linux, `paths.database` sits under `~/.local/share/linkdex/` by default.

## Path expansion

Both path values pass through `shellexpand::env`, so `$VAR` and `${VAR}` are
expanded (`src/config.rs` lines 153-155). Tilde is not expanded in config files:
`~` is only expanded for `linkdex find` targets (`src/cli.rs` lines 236-240). An
undefined variable is an error (`ConfigError::EnvVariableError`). Relative
paths are used as written, so prefer absolute paths in the config file; paths
written by `linkdex init` are already absolute.

## Skip patterns

Patterns are compiled into an `ignore` crate gitignore matcher rooted at
`paths.root` (`src/config.rs` lines 170-175) and matched against paths relative to
that root (`src/walker.rs` lines 85-90). The syntax is gitignore syntax:

- a basename pattern such as `.venv` matches at any depth;
- a leading `/` anchors the pattern at the root;
- `**` matches across directories;
- `!` negates an earlier pattern.

The predicate applies to every walked entry. Matching directories are pruned,
so nothing below them is scanned or recorded; matching files and symlinks are
skipped as well (`src/walker.rs` lines 81-93). Because skipped entries are not
recorded, symlinks that a later sync no longer finds are deleted from the
database by that sync (`src/database.rs` lines 168-198).

An absent `[skip]` section or an empty `patterns` list disables filtering
(`src/config.rs` lines 166-168).

Basename matching, leading-slash anchoring and empty patterns are covered by unit
tests in `src/config.rs` lines 198-280.

## Example

```toml
[paths]
root = "/path/to/scan"
database = "/path/to/symlinks.db"

[skip]
patterns = [".venv", "target", "node_modules"]
```

`linkdex init` writes this template with explanatory comments and
platform-specific absolute paths for `root` and `database`. Run `linkdex sync`
after editing the file; every command re-reads it on startup.
