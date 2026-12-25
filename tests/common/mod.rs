//! An application with the provider and a throwaway service account key, and a server on this
//! machine that stands in for a Google API.

#![allow(dead_code, reason = "each test file uses some of these")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;
use laravel_gcp::GcpServiceProvider;
use serde_json::{Value, json};
use tracing::Subscriber;
use tracing::span::{Attributes, Id};
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

/// TEST ONLY: the RSA key of the service account below.
pub const RSA_KEY: &str = include_str!("../fixtures/test-only-rsa.pem");
pub const ACCOUNT: &str = "app@test-project.iam.gserviceaccount.com";

/// A service account key, as `GOOGLE_CLOUD_KEY_FILE` holds it.
pub fn service_account() -> String {
    json!({
        "type": "service_account",
        "client_email": ACCOUNT,
        "private_key_id": "test-key-1",
        "private_key": RSA_KEY,
        "project_id": "test-project",
    })
    .to_string()
}

/// A `gcloud auth application-default login`, whose token comes from `token_uri`.
pub fn user_login(token_uri: &str) -> String {
    json!({
        "type": "authorized_user",
        "client_id": "test-client-id.apps.googleusercontent.com",
        "client_secret": "test-client-secret",
        "refresh_token": "test-refresh-token",
        "token_uri": token_uri,
    })
    .to_string()
}

/// An application with the test key, and without the project, endpoints, emulators or tracing of
/// the shell the tests run in. A blank variable is unset.
pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("GOOGLE_CLOUD_PROJECT", ""),
            ("GCLOUD_PROJECT", ""),
            ("PUBSUB_EMULATOR_HOST", ""),
            ("STORAGE_EMULATOR_HOST", ""),
            ("GOOGLE_CLOUD_RUST_LOGGING", ""),
        ])
        .with_env("GOOGLE_CLOUD_KEY_FILE", service_account())
        .with_providers(|providers| {
            providers.add(GcpServiceProvider);
        })
}

pub fn app() -> Application {
    configure().create()
}

/// A request a server on this machine received: its request line, headers and body.
pub struct Received {
    pub head: String,
    pub body: String,
}

impl Received {
    /// The method and the path, without the query, such as `GET /v1/projects/p/secrets/s`.
    pub fn target(&self) -> &str {
        let line = self.head.lines().next().unwrap_or_default();
        let line = line.strip_suffix(" HTTP/1.1").unwrap_or(line);

        line.split_once('?').map_or(line, |(target, _)| target)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }

    /// The claims of the service account's self-signed token in the request's `authorization`.
    pub fn token_claims(&self) -> Value {
        let token = self.header("authorization").unwrap();
        let jwt = token.strip_prefix("Bearer ").unwrap();
        let claims = jwt.split('.').nth(1).unwrap();

        serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap()
    }
}

/// A server on this machine that answers one request with `status` and the JSON `body`, and
/// returns the request.
pub fn serve_once(status: u16, body: &str) -> (String, JoinHandle<Received>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let response = format!(
        "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n{body}",
        body.len()
    );
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let (mut head, mut length) = (String::new(), 0);
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
            if line == "\r\n" {
                break;
            }
            head.push_str(&line);
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        reader.into_inner().write_all(response.as_bytes()).unwrap();

        Received {
            head,
            body: String::from_utf8_lossy(&body).into_owned(),
        }
    });

    (url, server)
}

/// Each span that opens, as the path of span names to it, such as `client_request > http_request`.
#[derive(Clone, Default)]
pub struct Spans(Arc<Mutex<Vec<String>>>);

impl Spans {
    pub fn paths(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Spans {
    fn on_new_span(&self, _attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let span = context.span(id).expect("the span just opened");
        let path: Vec<_> = span.scope().from_root().map(|span| span.name()).collect();

        self.0.lock().unwrap().push(path.join(" > "));
    }
}
