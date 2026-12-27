# Changelog

## 0.5.0

Released on 2026-12-27.

- Supports `laravel-rust` 0.7.0, which it now requires (`=0.7.0`). For `laravel-rust` 0.5, stay on 0.4. No change to the crate's API was forced.

## 0.4.1

Released on 2026-12-25.

- Added `gcp.service_account(key)` and `laravel_gcp::service_account(key)`: the clients of a service account key supplied at runtime, such as a customer's, kept once per key under its SHA-256, with the key's project. A key that isn't a service account's JSON key, or can't sign, fails with what to store instead, without quoting it.
- Added the `Advise` trait: `.advise()` on an SDK call's result puts what to do in front of Google refusing the credentials, such as a deleted key, or an account that lacks a permission.
- Added the `resourcemanager` (projects, folders and organizations), `iam` and `asset` (Cloud Asset Inventory) features, and `laravel_gcp::iam_policy` for their IAM policy types.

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
