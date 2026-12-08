use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::{Gcp, GcpConfig};

/// Registers [`Gcp`], the application's Google Cloud clients, and the `gcp:whoami` command.
///
/// Register it in `src/app.rs`:
///
/// ```no_run
/// use laravel::Application;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(laravel_gcp::GcpServiceProvider);
/// });
/// # let _ = app;
/// ```
///
/// The credentials are loaded the first time a client is asked for, so an application that never
/// calls Google Cloud never looks for them.
#[derive(Debug, Clone, Copy, Default)]
pub struct GcpServiceProvider;

impl ServiceProvider for GcpServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));

        app.singleton(|app: Container| async move {
            Gcp::new(app.config().section::<GcpConfig>().clone())
        });
    }
}
