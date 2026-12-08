use std::collections::HashMap;
use std::fmt;

use laravel::config::{Env, Section};

use crate::services::SERVICES;

/// The project, credentials, endpoints and emulators every client shares, read from the variables
/// Google's own tools read.
///
/// Set fields in `with_config` to override the environment. Without a key, the clients use
/// Application Default Credentials, as Google's libraries find them: a `gcloud auth
/// application-default login`, or the metadata server on Google Cloud.
#[derive(Clone, Section)]
pub struct GcpConfig {
    /// The project, or `None` for the key's own `project_id`. `GOOGLE_CLOUD_PROJECT` wins over
    /// `GCLOUD_PROJECT`, as it does for Google's libraries.
    #[env("GOOGLE_CLOUD_PROJECT", "GCLOUD_PROJECT")]
    pub project: Option<String>,
    /// A credentials file, or its JSON itself, such as a service account key. `GOOGLE_CLOUD_KEY_FILE`
    /// wins over `GOOGLE_APPLICATION_CREDENTIALS`, which holds a path. Without either, Application
    /// Default Credentials.
    #[env("GOOGLE_CLOUD_KEY_FILE", "GOOGLE_APPLICATION_CREDENTIALS")]
    pub key_file: Option<String>,
    /// Each service's endpoint, by the name of its feature, read from
    /// `GOOGLE_CLOUD_ENDPOINT_<SERVICE>`, such as `GOOGLE_CLOUD_ENDPOINT_AIPLATFORM` for Vertex AI
    /// in one region.
    #[env(with = endpoints)]
    pub endpoints: HashMap<String, String>,
    /// Each service's emulator, by the name of its feature: `PUBSUB_EMULATOR_HOST` and
    /// `STORAGE_EMULATOR_HOST`, such as `localhost:8085`. A client of a service with an emulator
    /// sends to it without credentials, whatever its endpoint.
    #[env(with = emulators)]
    pub emulators: HashMap<String, String>,
    /// Whether the clients open the Google Cloud SDK's spans, read from
    /// `GOOGLE_CLOUD_RUST_LOGGING`, as the SDK reads it. Its `debug` spans hold the requests and
    /// responses, such as a secret's payload.
    #[env("GOOGLE_CLOUD_RUST_LOGGING")]
    pub tracing: bool,
}

/// The emulator variables Google's tools read, for the packaged services with an emulator.
const EMULATORS: [(&str, &str); 2] = [
    ("pubsub", "PUBSUB_EMULATOR_HOST"),
    ("storage", "STORAGE_EMULATOR_HOST"),
];

impl GcpConfig {
    /// The endpoint of `service`'s emulator, with `http://` when the host has no scheme, as
    /// Google's tools take it.
    pub(crate) fn emulator(&self, service: &str) -> Option<String> {
        let host = self.emulators.get(service)?;

        Some(if host.contains("://") {
            host.clone()
        } else {
            format!("http://{host}")
        })
    }
}

/// Leaves out a key given as JSON, which holds the private key.
impl fmt::Debug for GcpConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key_file = self.key_file.as_deref().map(|key| {
            if crate::credentials::is_json(key) {
                "[json]"
            } else {
                key
            }
        });

        f.debug_struct("GcpConfig")
            .field("project", &self.project)
            .field("key_file", &key_file)
            .field("endpoints", &self.endpoints)
            .field("emulators", &self.emulators)
            .field("tracing", &self.tracing)
            .finish()
    }
}

fn endpoints(env: &Env) -> Option<HashMap<String, String>> {
    let endpoints = SERVICES.iter().filter_map(|service| {
        let variable = format!("GOOGLE_CLOUD_ENDPOINT_{}", service.to_ascii_uppercase());
        Some(((*service).to_owned(), env.get(&variable)?))
    });

    Some(endpoints.collect())
}

fn emulators(env: &Env) -> Option<HashMap<String, String>> {
    let emulators = EMULATORS
        .iter()
        .filter_map(|(service, variable)| Some(((*service).to_owned(), env.get(variable)?)));

    Some(emulators.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(variables: &[(&str, &str)]) -> GcpConfig {
        GcpConfig::from_env(&Env::from_iter(variables.iter().copied()))
    }

    #[test]
    fn the_project_comes_from_google_cloud_project_before_gcloud_project() {
        let config = read(&[
            ("GCLOUD_PROJECT", "old-project"),
            ("GOOGLE_CLOUD_PROJECT", "my-project"),
        ]);
        assert_eq!(config.project.as_deref(), Some("my-project"));

        let config = read(&[("GCLOUD_PROJECT", "old-project")]);
        assert_eq!(config.project.as_deref(), Some("old-project"));
    }

    #[test]
    fn google_cloud_key_file_wins_over_google_application_credentials() {
        let config = read(&[
            ("GOOGLE_APPLICATION_CREDENTIALS", "/etc/adc.json"),
            ("GOOGLE_CLOUD_KEY_FILE", "/etc/key.json"),
        ]);
        assert_eq!(config.key_file.as_deref(), Some("/etc/key.json"));

        let config = read(&[("GOOGLE_APPLICATION_CREDENTIALS", "/etc/adc.json")]);
        assert_eq!(config.key_file.as_deref(), Some("/etc/adc.json"));

        assert_eq!(read(&[]).key_file, None);
    }

    #[test]
    fn each_service_reads_its_own_endpoint() {
        let config = read(&[
            (
                "GOOGLE_CLOUD_ENDPOINT_AIPLATFORM",
                "https://europe-west4-aiplatform.googleapis.com",
            ),
            (
                "GOOGLE_CLOUD_ENDPOINT_SPEECH",
                "https://ignored.example.com",
            ),
        ]);

        assert_eq!(
            config.endpoints,
            HashMap::from([(
                "aiplatform".to_owned(),
                "https://europe-west4-aiplatform.googleapis.com".to_owned()
            )])
        );
    }

    #[test]
    fn an_emulator_host_without_a_scheme_is_plain_http() {
        let config = read(&[
            ("PUBSUB_EMULATOR_HOST", "localhost:8085"),
            ("STORAGE_EMULATOR_HOST", "https://gcs.test:4443"),
        ]);

        assert_eq!(
            config.emulator("pubsub").as_deref(),
            Some("http://localhost:8085")
        );
        assert_eq!(
            config.emulator("storage").as_deref(),
            Some("https://gcs.test:4443")
        );
        assert_eq!(config.emulator("secretmanager"), None);
    }

    #[test]
    fn the_sdks_spans_stay_off_unless_google_cloud_rust_logging_is_true() {
        assert!(!read(&[]).tracing);
        assert!(read(&[("GOOGLE_CLOUD_RUST_LOGGING", "true")]).tracing);
    }

    #[test]
    fn a_key_given_as_json_stays_out_of_debug_output() {
        let config = read(&[(
            "GOOGLE_CLOUD_KEY_FILE",
            r#"{"type": "service_account", "private_key": "test-private-key"}"#,
        )]);
        let debug = format!("{config:?}");

        assert!(!debug.contains("test-private-key"), "{debug}");
        assert!(debug.contains(r#"key_file: Some("[json]")"#), "{debug}");

        let config = read(&[("GOOGLE_CLOUD_KEY_FILE", "/etc/key.json")]);
        assert!(format!("{config:?}").contains("/etc/key.json"));
    }
}
