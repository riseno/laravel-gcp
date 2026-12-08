use google_cloud_auth::credentials::Credentials;
use google_cloud_gax::client_builder::ClientBuilder;

/// A client builder that [`Gcp::configure`](crate::Gcp::configure) sets up: every generated
/// client's, such as `SecretManagerService::builder()`, and the Cloud Storage and Pub/Sub ones.
pub trait Configurable: Sized {
    /// Sends to `endpoint` instead of the service's default one.
    fn endpoint(self, endpoint: String) -> Self;

    /// Authenticates with `credentials`.
    fn credentials(self, credentials: Credentials) -> Self;

    /// Opens the SDK's spans for each call.
    fn tracing(self) -> Self;
}

impl<F> Configurable for ClientBuilder<F, Credentials> {
    fn endpoint(self, endpoint: String) -> Self {
        self.with_endpoint(endpoint)
    }

    fn credentials(self, credentials: Credentials) -> Self {
        self.with_credentials(credentials)
    }

    fn tracing(self) -> Self {
        self.with_tracing()
    }
}

#[cfg(feature = "storage")]
impl Configurable for crate::storage::builder::storage::ClientBuilder {
    fn endpoint(self, endpoint: String) -> Self {
        self.with_endpoint(endpoint)
    }

    fn credentials(self, credentials: Credentials) -> Self {
        self.with_credentials(credentials)
    }

    fn tracing(self) -> Self {
        self.with_tracing()
    }
}

#[cfg(feature = "pubsub")]
impl Configurable for crate::pubsub::builder::publisher::BasePublisherBuilder {
    fn endpoint(self, endpoint: String) -> Self {
        self.with_endpoint(endpoint)
    }

    fn credentials(self, credentials: Credentials) -> Self {
        self.with_credentials(credentials)
    }

    fn tracing(self) -> Self {
        self.with_tracing()
    }
}

#[cfg(feature = "pubsub")]
impl Configurable for crate::pubsub::builder::subscriber::ClientBuilder {
    fn endpoint(self, endpoint: String) -> Self {
        self.with_endpoint(endpoint)
    }

    fn credentials(self, credentials: Credentials) -> Self {
        self.with_credentials(credentials)
    }

    /// The subscriber has no spans of its own to open.
    fn tracing(self) -> Self {
        self
    }
}
