//! Pub/Sub and Cloud Storage against their emulators, which CI starts: Google's Pub/Sub emulator
//! and fake-gcs-server. Each test is skipped, saying why, when its emulator's variable isn't set
//! in the process or nothing answers there.

mod common;

use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use laravel::http::client::Client;
use laravel_gcp::pubsub::model::Message;
use serde_json::json;

use common::configure;

/// The emulator's host in `variable`, when something answers there.
fn emulator(variable: &str) -> Option<String> {
    let Ok(host) = std::env::var(variable) else {
        eprintln!("skipped: {variable} isn't set");
        return None;
    };
    let address = host.rsplit("://").next().unwrap_or(&host);
    let answers = address.to_socket_addrs().is_ok_and(|mut addresses| {
        addresses
            .any(|address| TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_ok())
    });
    if !answers {
        eprintln!("skipped: nothing answers at {variable}={host}");
        return None;
    }

    Some(host)
}

/// A name no earlier run used, since an emulator keeps what it's given.
fn unique(name: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();

    format!("{name}-{}-{}", std::process::id(), now.as_micros())
}

#[laravel::test]
async fn pubsub_publishes_and_receives_through_the_emulator() {
    let Some(host) = emulator("PUBSUB_EMULATOR_HOST") else {
        return;
    };
    let app = configure().with_env("PUBSUB_EMULATOR_HOST", host).create();
    let topic = format!("projects/test-project/topics/{}", unique("orders"));
    let subscription = format!("projects/test-project/subscriptions/{}", unique("shipping"));

    app.scope(async || {
        let topics = laravel_gcp::pubsub_topic_admin().await.unwrap();
        topics.create_topic().set_name(&topic).send().await.unwrap();
        let subscriptions = laravel_gcp::pubsub_subscription_admin().await.unwrap();
        subscriptions
            .create_subscription()
            .set_name(&subscription)
            .set_topic(&topic)
            .send()
            .await
            .unwrap();

        let publisher = laravel_gcp::pubsub_publisher().await.unwrap();
        let orders = publisher.publisher(&topic).build();
        orders
            .publish(Message::new().set_data("shipped"))
            .await
            .unwrap();

        let subscriber = laravel_gcp::pubsub_subscriber().await.unwrap();
        let mut messages = subscriber.subscribe(&subscription).build();
        let (message, handler) = tokio::time::timeout(Duration::from_secs(30), messages.next())
            .await
            .expect("a message within 30 seconds")
            .unwrap()
            .unwrap();

        assert_eq!(message.data, "shipped");
        handler.ack();
    })
    .await;
}

#[laravel::test]
async fn storage_writes_and_reads_an_object_through_fake_gcs_server() {
    let Some(host) = emulator("STORAGE_EMULATOR_HOST") else {
        return;
    };
    let app = configure()
        .with_env("STORAGE_EMULATOR_HOST", &host)
        .create();
    let bucket = unique("invoices");

    app.scope(async || {
        // The bucket comes from the JSON API, which fake-gcs-server serves. StorageControl makes
        // buckets over gRPC.
        let base = if host.contains("://") {
            host.clone()
        } else {
            format!("http://{host}")
        };
        Client::new()
            .post(format!("{base}/storage/v1/b?project=test-project"))
            .json(json!({"name": bucket}))
            .ensure_successful()
            .send()
            .await
            .unwrap();

        let storage = laravel_gcp::storage().await.unwrap();
        let path = format!("projects/_/buckets/{bucket}");
        storage
            .write_object(&path, "2026/42.txt", "hello")
            .send_buffered()
            .await
            .unwrap();

        let mut reader = storage
            .read_object(&path, "2026/42.txt")
            .send()
            .await
            .unwrap();
        let mut contents = Vec::new();
        while let Some(chunk) = reader.next().await.transpose().unwrap() {
            contents.extend_from_slice(&chunk);
        }

        assert_eq!(contents, b"hello");
    })
    .await;
}
