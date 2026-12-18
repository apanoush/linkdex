# Configuration

`linkdex` reads one TOML file at startup for every command except `init`, which
writes the starter file instead. On Linux it lives at
`~/.config/linkdex/config.toml`, derived from
`directories::ProjectDirs::from("net", "apanoush", "linkdex")`
(`src/config.rs` lines 92-95); the `directories` crate also honors `XDG_CONFIG_HOME`.
Run `linkdex init` to write the embedded `defaults/config.toml` template
(`src/config.rs` lines 10-11); it creates missing parent directories and refuses
to overwrite an existing file. The file is required for other commands: a missing
file aborts with `ConfigFileNotFound` (`src/config.rs` lines 72-75).

## Keys

| Key | Required | Type | Default | Meaning |
| --- | --- | --- | --- | --- |
| `paths.root` | yes | string | none | Root directory to scan. Must exist and be a directory for `sync` (`src/walker.rs` lines 34-36). |
| `paths.database` | yes | string | none | SQLite file used for analytics. Created by SQLite when absent (`src/database.rs` lines 47-60). |
| `skip.patterns` | no | array of strings | `[]` | Gitignore-style patterns excluded from the scan (`src/config.rs` lines 126-140). |

Unknown keys are ignored by the deserializer.

## Path expansion

Both path values pass through `shellexpand::env`, so `$VAR` and `${VAR}` are
expanded (`src/config.rs` lines 114-117). Tilde is not expanded in config files:
`~` is only expanded for `linkdex find` targets (`src/cli.rs` lines 236-240). An
undefined variable is an error (`ConfigError::EnvVariableError`). Relative
paths are used as written, so prefer absolute paths in the config file.

## Skip patterns

Patterns are compiled into an `ignore` crate gitignore matcher rooted at
`paths.root` (`src/config.rs` lines 131-135) and matched against paths relative to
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
(`src/config.rs` lines 127-129).

The gitignore semantics are covered by unit tests in `src/config.rs` lines 159-223.

## Example

```toml
[paths]
root = "$HOME/data"
database = "$HOME/.local/share/linkdex/symlinks.db"

[skip]
patterns = [".venv", "target", "node_modules"]
```

`linkdex init` writes this starter template with explanatory comments. Run
`linkdex sync` after editing the file; every command re-reads it on startup.
