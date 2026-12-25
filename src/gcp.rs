use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use google_cloud_auth::credentials::{AccessTokenCredentials, anonymous};
use google_cloud_auth::signer::Signer;
use serde_json::Value;
use tokio::sync::OnceCell;

use crate::{Configurable, GcpConfig};

/// The application's Google Cloud clients, which share the project and the credentials read from
/// [`GcpConfig`], or a service account's, from [`service_account`](Self::service_account).
///
/// [`GcpServiceProvider`](crate::GcpServiceProvider) registers it as a singleton, so a handler
/// or command can take it as `Inject<Gcp>`, and ask it for a client of each packaged service, such
/// as `gcp.storage()` with the `storage` feature:
///
/// ```no_run
/// use laravel::container::Inject;
/// use laravel_gcp::Gcp;
///
/// async fn project(gcp: Inject<Gcp>) -> laravel::Result<String> {
///     Ok(gcp.project().unwrap_or_default().to_owned())
/// }
/// ```
#[derive(Debug)]
pub struct Gcp {
    pub(crate) config: GcpConfig,
    project: Option<String>,
    credentials: AccessTokenCredentials,
    signer: Option<Signer>,
    clients: Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
    /// Each service account's clients, under the SHA-256 of its key.
    pub(crate) service_accounts: Mutex<HashMap<[u8; 32], Arc<Gcp>>>,
}

impl Gcp {
    /// Loads the key, or Application Default Credentials, which fetch no token until a call needs
    /// one.
    pub(crate) fn new(config: GcpConfig) -> laravel::Result<Self> {
        let key = config
            .key_file
            .as_deref()
            .map(crate::credentials::read)
            .transpose()?;

        Self::with_key(config, key)
    }

    /// The clients of `key`, or of Application Default Credentials without one, with the
    /// configured project or the key's.
    pub(crate) fn with_key(config: GcpConfig, key: Option<Value>) -> laravel::Result<Self> {
        let project = config.project.clone().or_else(|| {
            let project = key.as_ref()?.get("project_id")?.as_str()?;
            Some(project.to_owned())
        });
        let (credentials, signer) = crate::credentials::load(key)?;

        Ok(Self {
            config,
            project,
            credentials,
            signer,
            clients: Mutex::default(),
            service_accounts: Mutex::default(),
        })
    }

    /// The project: `GOOGLE_CLOUD_PROJECT`, or the key's `project_id`.
    pub fn project(&self) -> Option<&str> {
        self.project.as_deref()
    }

    /// The credentials every client shares, which cache their token. Ask them for one to call a
    /// Google API with Laravel's HTTP client, as `access_token().await?.token`.
    pub fn credentials(&self) -> &AccessTokenCredentials {
        &self.credentials
    }

    /// A signer for the credentials, as Cloud Storage's signed URLs take it, or `None` for
    /// credentials that can't sign, such as a user's `gcloud` login. A service account key signs
    /// here, and the metadata server's account through the IAM API.
    pub fn signer(&self) -> Option<&Signer> {
        self.signer.as_ref()
    }

    /// Sets up `builder` for `service`, the name of its feature: the service's emulator, without
    /// credentials, when it has one, or the shared credentials and the service's endpoint, and
    /// the SDK's spans with [`tracing`](GcpConfig::tracing).
    ///
    /// For a client of a crate this one doesn't package, pass its builder, and name the service
    /// whose endpoint and emulator it takes, as [`client`](crate::client) shows.
    pub fn configure<B: Configurable>(&self, service: &str, builder: B) -> B {
        let builder = match self.config.emulator(service) {
            Some(emulator) => builder
                .endpoint(emulator)
                .credentials(anonymous::Builder::new().build()),
            None => {
                let builder = builder.credentials(self.credentials.clone().into());
                match self.config.endpoints.get(service) {
                    Some(endpoint) => builder.endpoint(endpoint.clone()),
                    None => builder,
                }
            }
        };

        if self.config.tracing {
            builder.tracing()
        } else {
            builder
        }
    }

    /// The client of type `C`, which `new` builds the first time it's asked for. Later calls
    /// return a clone of that client, whatever `new` they pass. A build that fails is tried again
    /// on the next call.
    ///
    /// For a service this crate doesn't package, pass a closure that builds its client from
    /// [`configure`](Self::configure). A packaged service's method, such as `storage`, keeps its
    /// client in the same place, so it returns whichever client of its type was built first.
    ///
    /// # Errors
    ///
    /// Fails when `new` fails.
    pub async fn client<C, F, Fut, E>(&self, new: F) -> laravel::Result<C>
    where
        C: Clone + Send + Sync + 'static,
        F: FnOnce(&Self) -> Fut,
        Fut: Future<Output = Result<C, E>>,
        laravel::Error: From<E>,
    {
        let cell = self
            .clients
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(TypeId::of::<C>())
            .or_insert_with(|| Arc::new(OnceCell::<C>::new()))
            .clone()
            .downcast::<OnceCell<C>>()
            .expect("each client is kept under its own type");

        Ok(cell.get_or_try_init(|| new(self)).await?.clone())
    }
}

/// The application's client of type `C`, as [`Gcp::client`] returns it, for a service this crate
/// doesn't package:
///
/// ```ignore
/// let speech = laravel_gcp::client(|gcp| {
///     gcp.configure("speech", google_cloud_speech_v2::client::Speech::builder()).build()
/// })
/// .await?;
/// ```
///
/// # Errors
///
/// Fails when [`GcpServiceProvider`](crate::GcpServiceProvider) isn't registered, its credentials
/// can't be loaded, or `new` fails.
///
/// # Panics
///
/// Panics outside the application, as [`laravel::resolve`] does.
pub async fn client<C, F, Fut, E>(new: F) -> laravel::Result<C>
where
    C: Clone + Send + Sync + 'static,
    F: FnOnce(&Gcp) -> Fut,
    Fut: Future<Output = Result<C, E>>,
    laravel::Error: From<E>,
{
    laravel::resolve::<Gcp>().await?.client(new).await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::credentials::tests::service_account;

    pub(crate) fn gcp(config: GcpConfig) -> Gcp {
        Gcp::new(GcpConfig {
            key_file: Some(service_account().to_string()),
            ..config
        })
        .unwrap()
    }

    #[derive(Clone)]
    struct Firestore(usize);

    #[derive(Clone)]
    struct Spanner;

    #[laravel::test]
    async fn each_type_of_client_is_built_once() {
        let gcp = gcp(GcpConfig::default());
        let built = AtomicUsize::new(0);
        let new = |_: &Gcp| async {
            Ok::<_, laravel::Error>(Firestore(built.fetch_add(1, Ordering::SeqCst)))
        };

        assert_eq!(gcp.client(new).await.unwrap().0, 0);
        assert_eq!(gcp.client(new).await.unwrap().0, 0);
        assert_eq!(built.load(Ordering::SeqCst), 1);

        gcp.client(|_| async { Ok::<_, laravel::Error>(Spanner) })
            .await
            .unwrap();
        assert_eq!(gcp.client(new).await.unwrap().0, 0);
        assert_eq!(built.load(Ordering::SeqCst), 1);
    }

    #[laravel::test]
    async fn a_client_that_fails_to_build_is_built_again_next_time() {
        let gcp = gcp(GcpConfig::default());

        let error = gcp
            .client(|_| async { Err::<Spanner, _>(laravel::Error::msg("no network")) })
            .await;
        assert!(error.is_err());

        gcp.client(|_| async { Ok::<_, laravel::Error>(Spanner) })
            .await
            .unwrap();
    }

    #[laravel::test]
    async fn the_project_is_the_configured_one_or_the_keys() {
        assert_eq!(gcp(GcpConfig::default()).project(), Some("test-project"));

        let config = GcpConfig {
            project: Some("my-project".to_owned()),
            ..GcpConfig::default()
        };
        assert_eq!(gcp(config).project(), Some("my-project"));
    }

    #[laravel::test]
    async fn a_key_file_that_cant_be_read_fails_the_service() {
        let error = Gcp::new(GcpConfig {
            key_file: Some("/nonexistent/key.json".to_owned()),
            ..GcpConfig::default()
        })
        .unwrap_err();

        assert!(error.to_string().contains("can't be read"), "{error}");
    }

    #[laravel::test]
    async fn the_key_stays_out_of_debug_output() {
        let debug = format!("{:?}", gcp(GcpConfig::default()));

        assert!(!debug.contains("PRIVATE KEY"), "{debug}");
    }
}
