//! The services this crate packages. Each one, behind the Cargo feature of its name, is a
//! re-export of its `google-cloud-*` crate, such as `laravel_gcp::storage::model::Object`, and a
//! method of [`Gcp`] and a helper for each of its clients, such as `gcp.storage()` and
//! `laravel_gcp::storage().await?`.

pub(crate) mod configurable;

use crate::Gcp;

/// The `google-cloud-aiplatform-v1` crate, for Vertex AI's `client`, `model` and the rest.
#[cfg(feature = "aiplatform")]
pub use google_cloud_aiplatform_v1 as aiplatform;
/// The `google-cloud-asset-v1` crate, for Cloud Asset Inventory's `client`, `model` and the rest.
#[cfg(feature = "asset")]
pub use google_cloud_asset_v1 as asset;
/// The `google-cloud-bigquery-v2` crate, for BigQuery's `client`, `model` and the rest.
#[cfg(feature = "bigquery")]
pub use google_cloud_bigquery_v2 as bigquery;
/// The `google-cloud-iam-admin-v1` crate, for IAM's `client`, `model` and the rest: roles,
/// permissions and service accounts.
#[cfg(feature = "iam")]
pub use google_cloud_iam_admin_v1 as iam;
/// The `google-cloud-iam-v1` crate, for the IAM policies that Resource Manager, IAM and Cloud
/// Asset Inventory take and return, such as `iam_policy::model::Binding`.
#[cfg(any(feature = "asset", feature = "iam", feature = "resourcemanager"))]
pub use google_cloud_iam_v1 as iam_policy;
/// The `google-cloud-kms-v1` crate, for Cloud KMS's `client`, `model` and the rest.
#[cfg(feature = "kms")]
pub use google_cloud_kms_v1 as kms;
/// The `google-cloud-logging-v2` crate, for Cloud Logging's `client`, `model` and the rest.
#[cfg(feature = "logging")]
pub use google_cloud_logging_v2 as logging;
/// The `google-cloud-pubsub` crate, for Pub/Sub's `client`, `model` and the rest.
#[cfg(feature = "pubsub")]
pub use google_cloud_pubsub as pubsub;
/// The `google-cloud-resourcemanager-v3` crate, for Resource Manager's `client`, `model` and the
/// rest: projects, folders and organizations, and their IAM policies.
#[cfg(feature = "resourcemanager")]
pub use google_cloud_resourcemanager_v3 as resourcemanager;
/// The `google-cloud-secretmanager-v1` crate, for Secret Manager's `client`, `model` and the
/// rest.
#[cfg(feature = "secretmanager")]
pub use google_cloud_secretmanager_v1 as secretmanager;
/// The `google-cloud-storage` crate, for Cloud Storage's `client`, `model` and the rest.
#[cfg(feature = "storage")]
pub use google_cloud_storage as storage;
/// The `google-cloud-tasks-v2` crate, for Cloud Tasks' `client`, `model` and the rest.
#[cfg(feature = "tasks")]
pub use google_cloud_tasks_v2 as tasks;
/// The `google-cloud-translation-v3` crate, for Cloud Translation's `client`, `model` and the
/// rest.
#[cfg(feature = "translation")]
pub use google_cloud_translation_v3 as translation;

macro_rules! services {
    ($($(#[$cfg:meta])? $name:ident $service:literal $client:ty, $title:literal;)*) => {
        /// The service of each packaged client, which its endpoint and emulator are kept under.
        pub(crate) const SERVICES: &[&str] = &[$($service),*];

        impl Gcp {
            $(
                $(#[$cfg])?
                #[doc = concat!("The ", $title, " client, built the first time it's asked for.")]
                ///
                /// # Errors
                ///
                /// Fails when the client can't be built, such as for an endpoint that isn't a URL.
                pub async fn $name(&self) -> laravel::Result<$client> {
                    self.client(|gcp| gcp.configure($service, <$client>::builder()).build()).await
                }
            )*
        }

        $(
            $(#[$cfg])?
            #[doc = concat!("The application's ", $title, " client, as [`Gcp::", stringify!($name), "`] returns it.")]
            ///
            /// # Errors
            ///
            /// Fails when [`GcpServiceProvider`](crate::GcpServiceProvider) isn't registered, its
            /// credentials can't be loaded, or the client can't be built.
            ///
            /// # Panics
            ///
            /// Panics outside the application, as [`laravel::resolve`] does.
            pub async fn $name() -> laravel::Result<$client> {
                laravel::resolve::<Gcp>().await?.$name().await
            }
        )*

        #[cfg(test)]
        #[laravel::test]
        #[allow(unused_variables, reason = "without a service's feature, there's no client to build")]
        async fn each_service_builds_its_client() {
            use laravel::testing::prelude::*;

            // Starting an application installs the TLS provider that the clients use.
            let _app = Application::configure().for_testing(env!("CARGO_MANIFEST_DIR")).create();
            let gcp = crate::gcp::tests::gcp(crate::GcpConfig::default());

            $(
                $(#[$cfg])?
                gcp.$name().await.unwrap();
            )*
        }
    };
}

services! {
    #[cfg(feature = "aiplatform")] aiplatform "aiplatform" aiplatform::client::PredictionService, "Vertex AI prediction";
    #[cfg(feature = "asset")] asset "asset" asset::client::AssetService, "Cloud Asset Inventory";
    #[cfg(feature = "bigquery")] bigquery "bigquery" bigquery::client::JobService, "BigQuery jobs";
    #[cfg(feature = "iam")] iam "iam" iam::client::Iam, "IAM";
    #[cfg(feature = "kms")] kms "kms" kms::client::KeyManagementService, "Cloud KMS";
    #[cfg(feature = "logging")] logging "logging" logging::client::LoggingServiceV2, "Cloud Logging";
    #[cfg(feature = "pubsub")] pubsub_publisher "pubsub" pubsub::client::BasePublisher, "Pub/Sub publisher";
    #[cfg(feature = "pubsub")] pubsub_subscriber "pubsub" pubsub::client::Subscriber, "Pub/Sub subscriber";
    #[cfg(feature = "pubsub")] pubsub_topic_admin "pubsub" pubsub::client::TopicAdmin, "Pub/Sub topic admin";
    #[cfg(feature = "pubsub")] pubsub_subscription_admin "pubsub" pubsub::client::SubscriptionAdmin, "Pub/Sub subscription admin";
    #[cfg(feature = "resourcemanager")] resourcemanager_projects "resourcemanager" resourcemanager::client::Projects, "Resource Manager projects";
    #[cfg(feature = "resourcemanager")] resourcemanager_folders "resourcemanager" resourcemanager::client::Folders, "Resource Manager folders";
    #[cfg(feature = "resourcemanager")] resourcemanager_organizations "resourcemanager" resourcemanager::client::Organizations, "Resource Manager organizations";
    #[cfg(feature = "secretmanager")] secretmanager "secretmanager" secretmanager::client::SecretManagerService, "Secret Manager";
    #[cfg(feature = "storage")] storage "storage" storage::client::Storage, "Cloud Storage";
    #[cfg(feature = "storage")] storage_control "storage" storage::client::StorageControl, "Cloud Storage control plane";
    #[cfg(feature = "tasks")] tasks "tasks" tasks::client::CloudTasks, "Cloud Tasks";
    #[cfg(feature = "translation")] translation "translation" translation::client::TranslationService, "Cloud Translation";
}
