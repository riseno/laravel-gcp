# Changelog

## 0.4.0

Released on 2026-12-23.

- Supports `laravel-rust` 0.5.0, which it now requires (`=0.5.0`). For `laravel-rust` 0.4, stay on 0.3. No change to the crate's API was forced, and the crate makes no database writes, so the retry of writes after a dropped connection doesn't touch it.

## 0.3.0

Released on 2026-12-20.

- Supports `laravel-rust` 0.4.0, which it now requires. For `laravel-rust` 0.3, stay on 0.2. No change to the crate's API was forced.
- Added the packages.atomesh.io page as the crate's homepage on crates.io.

## 0.2.1

- Reorganized the source into folders and rewrote the README; no API changes.

## 0.2.0

- Supports `laravel-rust` 0.3.0, which it now requires. For `laravel-rust` 0.2, stay on 0.1.
- No changes to the crate's API: 0.3.0's breaking changes (the database drivers, CSRF's `403`, fallbacks) don't touch it.

## 0.1.0

- First release: clients for nine Google Cloud services, one Cargo feature each, built from one shared set of credentials, with endpoints and emulators from the environment, and the `gcp:whoami` command.
