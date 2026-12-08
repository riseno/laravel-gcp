//! Google Cloud client libraries for Rust in Laravel Rust, configured from the application's
//! environment.
//!
//! [`GcpServiceProvider`] registers [`Gcp`], which loads one set of credentials from
//! [`GcpConfig`]: a key from `GOOGLE_CLOUD_KEY_FILE` or `GOOGLE_APPLICATION_CREDENTIALS`, or
//! Application Default Credentials, and the project from `GOOGLE_CLOUD_PROJECT`. Each service
//! this crate packages, behind the Cargo feature of its name, has a helper for each of its
//! clients, such as `laravel_gcp::storage().await?`, a method of [`Gcp`], such as
//! `gcp.storage()`, and its `google-cloud-*` crate under its name, such as
//! `laravel_gcp::storage::model`. [`client`] and [`Gcp::client`] build a client of any other
//! `google-cloud-*` crate, which [`Gcp::configure`] sets up. Each client is built once.
//!
//! The clients send their requests with the SDK's own HTTP and gRPC transports, which take no
//! other: `laravel::http::client::fake()` doesn't answer them. A service's emulator, from
//! `PUBSUB_EMULATOR_HOST` or `STORAGE_EMULATOR_HOST`, or a server of the test's own on
//! `GOOGLE_CLOUD_ENDPOINT_<SERVICE>`, answers them in tests. `gcp:whoami` prints the project and
//! the account the credentials belong to.

mod command;
mod config;
mod configurable;
mod credentials;
mod gcp;
mod provider;
mod services;

pub use config::GcpConfig;
pub use configurable::Configurable;
pub use gcp::{Gcp, client};
/// The `google-cloud-auth` crate, for the credentials and the [`Signer`](auth::signer::Signer).
pub use google_cloud_auth as auth;
/// The `google-cloud-gax` crate, for the errors, retry policies and request options.
pub use google_cloud_gax as gax;
pub use provider::GcpServiceProvider;
#[allow(
    unused_imports,
    reason = "without a service's feature, there's nothing to export"
)]
pub use services::*;
