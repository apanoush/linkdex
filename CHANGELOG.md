# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-18

### Added

- Add `linkdex init` to write a starter configuration from the embedded `defaults/config.toml` template with platform-specific default paths, without overwriting an existing file.

## [0.1.3] - 2026-12-18

### Changed

- Make the crate publication-ready: add crates.io metadata, declare the AGPL-3.0-only license, document `cargo install linkdex`, and refresh the dependency lockfile.

### Fixed

- `linkdex find` lists matches in path order so output no longer depends on scan completion order.

## [0.1.2] - 2026-12-18

### Added

- `linkdex find --broken` lists only broken symlinks pointing to a target, without the `(broken)` marker.

### Changed

- Rename the package and binary from `symlink_database`/`lndb` to `linkdex`, along with the config directory (`~/.config/linkdex`) and Windows installer.
