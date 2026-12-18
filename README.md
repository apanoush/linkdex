# linkdex

A small tool that indexes all symlinks found under a root directory into a SQLite database.

The filesystem is authoritative: the database is only for analytics and can be rebuilt from the filesystem at any time. The tool never touches the filesystem (no creation, no deletion, no rewriting of links).

## Features

- **Read-only indexing**: scans a root directory and records every symlink in SQLite without creating, deleting or rewriting links.
- **Rebuildable database**: the filesystem is the source of truth, so `linkdex sync` can rebuild the derived database at any time.
- **Scoped sync**: sync the whole root or a single `--subroot` subtree, leaving entries outside it untouched.
- **Skip rules**: exclude directories such as `.venv`, `target` or `node_modules` using gitignore-style patterns.
- **Link lookup**: find every symlink pointing to a given target, including broken links, and print relative or absolute paths.
- **Chain and cycle detection**: follow symlinks whose target is another symlink and flag chains that end at a missing target or revisit a node.
- **Analytics and dashboard**: inspect totals, broken coverage, most-linked files and folder groupings with `linkdex stats` or the interactive `linkdex tui`, with JSON output for scripting.
- **Config bootstrap**: `linkdex init` writes a starter config with platform-specific paths and never overwrites an existing one.

## Install

Install the published crate from crates.io:

```sh
cargo install linkdex
```

Or build from a checkout:

```sh
cargo build --release
```

Both produce the `linkdex` binary (Cargo package name `linkdex`). Building requires a Rust toolchain with edition 2024 support (Rust 1.85 or newer). `linkdex list` also needs `less` on `PATH`.

## Configuration

Configuration lives in the platform config directory for the `net/apanoush/linkdex` project (on Linux, `~/.config/linkdex/config.toml`) and is required by every command except `linkdex init`. Run `linkdex init` to write a starter config from the built-in template, filling the required paths with platform-specific absolute paths (it refuses to overwrite an existing file), or create the file yourself:

```toml
[paths]
root = "/path/to/scan"                                # root to scan
database = "/path/to/symlinks.db"                     # sqlite file to use

[skip]                                                # optional
patterns = [".venv", "target", "node_modules"]        # gitignore-style patterns
```

Both path keys are required. `$VAR` expressions are expanded in both paths; `~` is not expanded in config files (it is expanded in `linkdex find` targets). `linkdex init` sets `root` to the user's home directory plus `data` and `database` to the platform data directory plus `symlinks.db` (on Linux, `~/.local/share/linkdex/symlinks.db`). See [docs/config.md](https://github.com/apanoush/linkdex/blob/main/docs/config.md) for all keys, defaults and skip-pattern semantics.

## Usage

```
linkdex init
```

Writes a starter config to the platform config path (`~/.config/linkdex/config.toml` on Linux), creating parent directories and refusing to overwrite an existing file. `init` fills the required `paths.root` (home directory plus `data`) and `paths.database` (platform data directory plus `symlinks.db`) with absolute paths and adds common skip patterns; edit them as needed, then run `linkdex sync`.

```
linkdex sync [--subroot <PATH>]
```

Scans `root` (or the `--subroot` subtree, which must be inside `root`), imports every symlink into the database, and deletes database entries that no longer exist on the filesystem. When `--subroot` is given, only entries inside that subtree are candidates for deletion, so unrelated entries elsewhere are left untouched. Symlinks inside skipped directories are removed from the database by a full sync. A progress spinner shows the scan, then a bar shows the database writes.

```
linkdex import <PATH>
```

Adds a single symlink (given by path) to the database. The path must be a symlink and must resolve inside `root`.

```
linkdex find <TARGET> [--broken] [--absolute]
```

Lists every symlink in the database whose target matches `TARGET`. The target can be given as an absolute path, an expanded `$VAR`/`~` expression, or relative to the current directory (e.g. `linkdex find '$VAR/notes/note.md'`). By default paths are printed relative to `root`; `--absolute` prints absolute paths. Broken symlinks are marked `(broken)`; `--broken` lists only broken symlinks and omits the marker.

```
linkdex chains [--json]
```

Lists every symlink whose immediate target is another symlink, together with the rest of the chain. Paths are relative to `root`. A chain that ends at a missing target is marked `(broken)`; a chain that revisits a node is marked `(cycle)`. `--json` emits the report. The analysis reads the database, so a target symlink that was not scanned (for example one inside a skipped directory) is not detected; run `linkdex sync` first.

```
linkdex list [--broken] [--absolute]
```

Pages every symlink path in the database with `less`. `--broken` restricts the list to broken links; `--absolute` prints absolute paths instead of relative ones. In the full list, broken links are marked `(broken)`.

```
linkdex stats [--json] [--limit N] [--depth N]
```

Prints database analytics: totals and broken coverage, files with the most incoming links, folders by symlink count, target dirs by incoming links, the distribution of links per target, and broken links. The folder and target-dir lists group entries by the first `depth` path components of their containing directory (`--depth N`, default 2); an entry directly at the root is grouped under `(root)`. `--limit N` caps the file, folder, target-dir and broken lists (default 20; the links-per-target distribution is shown in full); `--json` emits the full statistics struct as JSON (one view model shared with the TUI).

```
linkdex tui
```

Opens an interactive dashboard over the same statistics view model, with seven views: Overview, Files, Folders, Target dirs, Broken, Distribution and Newest. It refuses to start when stdout is not a TTY. Keys: `q`/`Esc` quit, `Tab`/`h`/`l`/left/right switch views, `1`-`7` jump to a view, `j`/`k` scroll, `Home`/`End` or `g`/`G` jump to top/bottom, `[`/`]` change the folder grouping depth, `?` help, `r` reload from the database. On the Files, Folders and Target dirs views, `/` opens a case-insensitive regex filter (`Enter` applies, `Esc` cancels, an empty pattern clears it); the row counts and scrolling follow the filtered set.

## Status

Pre-1.0: the CLI, configuration format and JSON output may change between releases. See [CHANGELOG.md](https://github.com/apanoush/linkdex/blob/main/CHANGELOG.md) for released changes.

## Known limitations

- A symlink whose target exists but is unreadable (e.g. a path component is permission-restricted) is reported as `broken`, because target existence is checked via `canonicalize`/`stat` and *any* failure counts as broken. The tool does not distinguish `EACCES` from `ENOENT`.

## Storage

The database stores one row per symlink:

| column    | meaning                                              |
| --------- | ---------------------------------------------------- |
| `id`      | auto-incrementing primary key                        |
| `path`    | symlink location, relative to `root`                 |
| `target`  | resolved link target, relative to `root`             |
| `broken`  | `1` when the target does not exist                   |
| `added_at`| unix timestamp of first import                       |

Both `path` and `target` are stored relative to `root`, so entries stay readable and portable. A full `sync` rebuilds old databases that contain absolute paths: the relative rows are inserted and the stale absolute rows are pruned. A `--subroot` sync only prunes inside that subtree, so run one full sync after upgrading.

## Architecture

The crate is a library (`src/lib.rs`) plus a thin binary (`src/main.rs`). Each module has a single responsibility, terminal I/O stays in the binary, and the filesystem remains the source of truth. See [docs/architecture.md](https://github.com/apanoush/linkdex/blob/main/docs/architecture.md) for the module map, the `sync` data flow, the key invariants and the progress-reporting design.

## License

Licensed under the GNU Affero General Public License v3.0 only (AGPL-3.0-only). See [LICENSE](https://github.com/apanoush/linkdex/blob/main/LICENSE).
