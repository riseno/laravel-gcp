# laravel-gcp API reference

Every public item of laravel-gcp 0.2, the variables it reads, its features and its errors. The [README](../README.md) shows how to use them, and [docs.rs](https://docs.rs/laravel-gcp) has each item's documentation.

- [Provider](#provider)
- [Gcp](#gcp)
- [Helpers](#helpers)
- [Configurable](#configurable)
- [Features](#features)
- [Configuration](#configuration)
- [Key types](#key-types)
- [The gcp:whoami command](#the-gcpwhoami-command)
- [Errors](#errors)
- [Tracing and redaction](#tracing-and-redaction)
- [What's reused from Laravel Rust](#whats-reused-from-laravel-rust)

## Provider

`GcpServiceProvider` reads [`GcpConfig`](#configuration), registers `Gcp` as a singleton, and registers the `gcp:whoami` command. `Gcp` is built the first time it's resolved, so an application that never calls Google Cloud never looks for its credentials.

```rust
providers.add(laravel_gcp::GcpServiceProvider);
```

## Gcp

The application's Google Cloud clients, which share the project and one set of credentials. Take it as `Inject<Gcp>`, or with `laravel::resolve::<Gcp>()`.

| Method | Returns | What it does |
| --- | --- | --- |
| `project()` | `Option<&str>` | The project: `GOOGLE_CLOUD_PROJECT`, or the key's `project_id`. |
| `credentials()` | `&AccessTokenCredentials` | The credentials every client shares, which cache their token. `access_token().await?.token` is a token for a call of your own. |
| `signer()` | `Option<&Signer>` | A signer for the credentials, as Cloud Storage's signed URLs take it, or `None` for credentials that can't sign, such as a user's login. |
| `configure(service, builder)` | the builder | Sets up a [`Configurable`](#configurable) builder for `service`, the name of its feature: the service's emulator, without credentials, when it has one, or else the shared credentials and the service's endpoint, and the SDK's spans with `GOOGLE_CLOUD_RUST_LOGGING`. |
| `client(new)` | `laravel::Result<C>` | The client of type `C`, which the closure `new(&Gcp)` builds the first time, returning a future of `Result<C, E>`. Later calls return a clone of it, whatever `new` they pass. A build that fails is tried again on the next call. |
| `aiplatform()` | `laravel::Result<PredictionService>` | Vertex AI's prediction client, with `aiplatform`. |
| `bigquery()` | `laravel::Result<JobService>` | BigQuery's jobs client, with `bigquery`. |
| `kms()` | `laravel::Result<KeyManagementService>` | Cloud KMS's client, with `kms`. |
| `logging()` | `laravel::Result<LoggingServiceV2>` | Cloud Logging's client, with `logging`. |
| `pubsub_publisher()` | `laravel::Result<BasePublisher>` | Pub/Sub's publisher, with `pubsub`. Its `publisher(topic)` builds a topic's `Publisher`. |
| `pubsub_subscriber()` | `laravel::Result<Subscriber>` | Pub/Sub's subscriber, with `pubsub`. |
| `pubsub_topic_admin()` | `laravel::Result<TopicAdmin>` | Pub/Sub's topic admin, with `pubsub`. |
| `pubsub_subscription_admin()` | `laravel::Result<SubscriptionAdmin>` | Pub/Sub's subscription admin, with `pubsub`. |
| `secretmanager()` | `laravel::Result<SecretManagerService>` | Secret Manager's client, with `secretmanager`. |
| `storage()` | `laravel::Result<Storage>` | Cloud Storage's client for objects' data, with `storage`. |
| `storage_control()` | `laravel::Result<StorageControl>` | Cloud Storage's control plane, for buckets, listings and metadata, with `storage`. |
| `tasks()` | `laravel::Result<CloudTasks>` | Cloud Tasks' client, with `tasks`. |
| `translation()` | `laravel::Result<TranslationService>` | Cloud Translation's client, with `translation`. |

A packaged service's method keeps its client in the same place as `client`, under the client's type, so each returns whichever client of its type was built first. A method fails when its client can't be built, such as for an endpoint that isn't a URL. Each client's type is in its crate's `client` module, such as `laravel_gcp::kms::client::KeyManagementService`. `Gcp`'s `Debug` output holds no key.

## Helpers

Functions at the crate root, for code that has no `Gcp` at hand. Each resolves `Gcp` from the container and calls its method of the same name, so it fails when `GcpServiceProvider` isn't registered or the credentials can't be loaded, and panics outside the application, as `laravel::resolve` does.

| Function | Returns |
| --- | --- |
| `client(new)` | `laravel::Result<C>`, as `Gcp::client` |
| `aiplatform()`, `bigquery()`, `kms()`, `logging()`, `pubsub_publisher()`, `pubsub_subscriber()`, `pubsub_topic_admin()`, `pubsub_subscription_admin()`, `secretmanager()`, `storage()`, `storage_control()`, `tasks()`, `translation()` | the client, as `Gcp`'s method of that name, each with its feature |

## Configurable

The trait of a client builder that `Gcp::configure` sets up.

| Method | What it does |
| --- | --- |
| `endpoint(endpoint)` | Sends to `endpoint` instead of the service's default one. |
| `credentials(credentials)` | Authenticates with `credentials`. |
| `tracing()` | Opens the SDK's spans for each call. |

It's implemented for every generated client's builder (`gax::client_builder::ClientBuilder`), such as `SecretManagerService::builder()`, for Cloud Storage's `Storage::builder()`, and for Pub/Sub's `BasePublisher::builder()` and `Subscriber::builder()`. The subscriber has no spans of its own, so its `tracing()` changes nothing.

## Features

None is on by default. Each feature compiles one SDK crate, without its default features, re-exports it under the feature's name, and adds its clients.

| Feature | Path | Crate |
| --- | --- | --- |
| always | `laravel_gcp::auth` | `google-cloud-auth` 1.19, for the credentials and the `Signer` |
| always | `laravel_gcp::gax` | `google-cloud-gax` 1.15, for the errors, retry policies and request options |
| `aiplatform` | `laravel_gcp::aiplatform` | `google-cloud-aiplatform-v1` 1.19, with its `prediction-service` feature only |
| `bigquery` | `laravel_gcp::bigquery` | `google-cloud-bigquery-v2` 1.1 |
| `kms` | `laravel_gcp::kms` | `google-cloud-kms-v1` 1.17 |
| `logging` | `laravel_gcp::logging` | `google-cloud-logging-v2` 1.16 |
| `pubsub` | `laravel_gcp::pubsub` | `google-cloud-pubsub` 1.8 |
| `secretmanager` | `laravel_gcp::secretmanager` | `google-cloud-secretmanager-v1` 2 |
| `storage` | `laravel_gcp::storage` | `google-cloud-storage` 1.22 |
| `tasks` | `laravel_gcp::tasks` | `google-cloud-tasks-v2` 1.13 |
| `translation` | `laravel_gcp::translation` | `google-cloud-translation-v3` 1.15 |

- The SDK crates' default features compile aws-lc. Without them, the clients use the `ring` TLS provider that Laravel installs when the application starts.
- Vertex AI has a Cargo feature for each of its services. Others, turned on in a dependency of your own on `google-cloud-aiplatform-v1`, are in `laravel_gcp::aiplatform` too.
- All nine features have the same API, which one macro generates. docs.rs builds the nine by name, not `all-features`, so that a new service is measured first: docs.rs's rustdoc checks these nine in 3.6 GiB of its 6 GiB, where laravel-aws's fourteen ran out.

## Configuration

`GcpConfig` is a configuration section read from these variables, in the application's environment, so `.env` and `with_env` set them too. Every field is public, so `with_config` can set any of them.

| Variable | Field | Default | What it sets |
| --- | --- | --- | --- |
| `GOOGLE_CLOUD_PROJECT`, else `GCLOUD_PROJECT` | `project` | the key's `project_id` | The project, which `gcp.project()` returns |
| `GOOGLE_CLOUD_KEY_FILE`, else `GOOGLE_APPLICATION_CREDENTIALS` | `key_file` | none: Application Default Credentials | A key file, or its JSON itself, of one of the [key types](#key-types) |
| `GOOGLE_CLOUD_ENDPOINT_<SERVICE>` | `endpoints` | each service's own | A packaged service's endpoint, by its feature's name, such as `GOOGLE_CLOUD_ENDPOINT_AIPLATFORM` for Vertex AI in one region. Other services' endpoints go in `endpoints` in `with_config`. |
| `PUBSUB_EMULATOR_HOST` | `emulators`, under `pubsub` | none | The Pub/Sub emulator, such as `localhost:8085` |
| `STORAGE_EMULATOR_HOST` | `emulators`, under `storage` | none | A Cloud Storage emulator, such as fake-gcs-server at `localhost:4443` |
| `GOOGLE_CLOUD_RUST_LOGGING` | `tracing` | `false` | The SDK's [spans](#tracing-and-redaction), as the SDK reads the variable itself |

An emulator host without a scheme is plain HTTP, as with Google's tools, and a client of a service with an emulator sends to it without credentials, whatever its endpoint. `GcpConfig`'s `Debug` output shows `[json]` for a key given as JSON.

## Key types

The key's `type` picks its credentials, as Application Default Credentials does, since `google-cloud-auth` reads a key only from a file it finds itself.

| `type` | What it is | `signer()` |
| --- | --- | --- |
| `service_account` | A service account key | Signs on this machine |
| `impersonated_service_account` | A service account impersonated from other credentials | Signs through the IAM API |
| `authorized_user` | A user's login, from `gcloud auth application-default login` | `None` |
| `external_account` | Workload identity federation, for AWS, Azure, GitHub Actions or any OIDC provider | `None` |
| `external_account_authorized_user` | A workforce identity federation user's login | `None` |

Any other type is refused. Without a key, the credentials are Application Default Credentials: `GOOGLE_APPLICATION_CREDENTIALS` in the process's environment, a `gcloud auth application-default login`, or the metadata server, whose account signs through the IAM API. Signing through the IAM API needs the account to have the Service Account Token Creator role on itself.

## The gcp:whoami command

`cargo run -- gcp:whoami` fetches a token, so it fails when the credentials don't work, and prints whose it is.

| Line | From |
| --- | --- |
| `Project:` | `gcp.project()`, or `none, set GOOGLE_CLOUD_PROJECT` |
| `Principal:` | The signer's account, for a service account key, an impersonated account or the metadata server. For a user's login or a federated identity, the `email`, else the `sub`, that Google's token info endpoint (`https://oauth2.googleapis.com/tokeninfo`) gives for the token, or `unknown`. |

- The token info lookup goes through Laravel's HTTP client, with the token in the form body, so it has an `http_client` span and `client::fake()` answers it. It uses a `Client::new()` of this crate's own, so the application's `before_sending` hooks never see the token.
- A service account key signs its own token, so for one, it checks the key only on this machine: a deleted key shows up at the first call.
- It exits with `0`, or prints `The Google Cloud credentials couldn't be checked: <error>` and exits with `1`.

## Errors

Every fallible item returns `laravel::Result`. The SDK's and `google-cloud-auth`'s errors pass through as they are.

| When | The error says |
| --- | --- |
| A key file that can't be read | ``the Google Cloud key file `<path>` can't be read: <error>`` |
| A key that isn't JSON | `the Google Cloud key isn't JSON: <error>`, with a line and a column, never the key's text |
| A key of a type that isn't in [Key types](#key-types) | ``Google Cloud keys of type `<type>` aren't supported`` |

A key's error fails the call that first asks for a client, since the credentials are loaded then.

## Tracing and redaction

With `GOOGLE_CLOUD_RUST_LOGGING=true`, each call has:

- An `info` span, `client_request`, with the `rpc.method`, `gcp.client.service` and `gcp.resource.destination.id` attributes, and an `info` span for each attempt inside it, `http_request` or gRPC's, with the method, the URL template and the status. Signatures in URLs are redacted.
- A `debug` span named after its method, such as `access_secret_version`, and a `debug` event with its result. These hold the whole request and response, such as a secret's payload, a KMS plaintext or a Gemini prompt.

With the spans off, the SDK still sends the current span's trace context, as `traceparent`, on each request. The credentials' `Debug` output leaves out tokens and keys. `tests/leaks.rs` checks that no token, refresh token, client secret or key reaches a span or a log line, at any level, and `tests/tracing.rs` checks that the README's filter leaves `client_request > http_request`.

## What's reused from Laravel Rust

- **The configuration, container and console**: a derived `Section`, a singleton, and a `#[command]`.
- **Laravel's HTTP client** (`laravel::http::client`), for `gcp:whoami`'s token info lookup.
- **Laravel's TLS provider**: Laravel installs `ring` as the process's rustls provider when the application starts, and Google's clients, without their default features, use it.
