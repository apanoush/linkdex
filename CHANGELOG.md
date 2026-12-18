# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.2] - 2026-12-18

### Added

- `linkdex find --broken` lists only broken symlinks pointing to a target, without the `(broken)` marker.

### Changed

- Rename the package and binary from `symlink_database`/`lndb` to `linkdex`, along with the config directory (`~/.config/linkdex`) and Windows installer.
