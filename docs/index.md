# linkdex documentation

`linkdex` indexes every symlink under a root directory into a SQLite database for
analytics. The filesystem is authoritative: the database is derived state and
can be rebuilt with `linkdex sync`. The tool never creates, deletes or rewrites
links.

- [README](../README.md): install, command usage, storage schema and known
  limitations.
- [Configuration](config.md): every `config.toml` key, path expansion rules and
  skip-pattern semantics.
- [Architecture](architecture.md): module map, `sync` data flow, key invariants
  and progress reporting.
