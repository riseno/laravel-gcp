//! A customer's service account key, supplied at runtime: the Resource Manager, IAM and Cloud
//! Asset clients sign with it rather than the application's key, and `advise` says what to do
//! when Google refuses the key or the account lacks a permission.

mod common;

use laravel::testing::prelude::*;
use laravel_gcp::Advise;
use serde_json::json;

use common::{RSA_KEY, configure, serve_once};

const CUSTOMER: &str = "reqit@acme-prod.iam.gserviceaccount.com";

/// The customer's key: the test RSA key, under the customer's account and project.
fn customer_key() -> String {
    json!({
        "type": "service_account",
        "client_email": CUSTOMER,
        "private_key_id": "acme-key-1",
        "private_key": RSA_KEY,
        "project_id": "acme-prod",
    })
    .to_string()
}

/// An application whose `service`'s endpoint is `url`.
fn sending_to(service: &str, url: &str) -> Application {
    let variable = format!("GOOGLE_CLOUD_ENDPOINT_{}", service.to_ascii_uppercase());

    configure().with_env(variable, url).create()
}

#[laravel::test]
async fn resource_manager_reads_a_projects_policy_with_the_customers_key() {
    let (url, server) = serve_once(
        200,
        r#"{"version": 1, "etag": "BwYZ", "bindings": [{"role": "roles/viewer", "members": ["user:alice@acme.com"]}]}"#,
    );
    let app = sending_to("resourcemanager", &url);

    let policy = app
        .scope(async || {
            let customer = laravel_gcp::service_account(&customer_key()).await.unwrap();
            assert_eq!(customer.project(), Some("acme-prod"));

            let projects = customer.resourcemanager_projects().await.unwrap();
            projects
                .get_iam_policy()
                .set_resource("projects/acme-prod")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(policy.bindings[0].role, "roles/viewer");
    let request = server.join().unwrap();
    assert_eq!(request.target(), "POST /v3/projects/acme-prod:getIamPolicy");
    assert_eq!(request.token_claims()["iss"], CUSTOMER);
}

#[laravel::test]
async fn iam_lists_roles_with_the_customers_key() {
    let (url, server) = serve_once(
        200,
        r#"{"roles": [{"name": "roles/viewer", "title": "Viewer"}]}"#,
    );
    let app = sending_to("iam", &url);

    let roles = app
        .scope(async || {
            let customer = laravel_gcp::service_account(&customer_key()).await.unwrap();
            customer
                .iam()
                .await
                .unwrap()
                .list_roles()
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(roles.roles[0].title, "Viewer");
    let request = server.join().unwrap();
    assert_eq!(request.target(), "GET /v1/roles");
    assert_eq!(request.token_claims()["iss"], CUSTOMER);
}

#[laravel::test]
async fn cloud_asset_searches_resources_with_the_customers_key() {
    let (url, server) = serve_once(
        200,
        r#"{"results": [{"name": "//storage.googleapis.com/acme-logs", "assetType": "storage.googleapis.com/Bucket"}]}"#,
    );
    let app = sending_to("asset", &url);

    let found = app
        .scope(async || {
            let customer = laravel_gcp::service_account(&customer_key()).await.unwrap();
            let assets = customer.asset().await.unwrap();
            assets
                .search_all_resources()
                .set_scope("projects/acme-prod")
                .send()
                .await
                .unwrap()
        })
        .await;

    assert_eq!(found.results[0].name, "//storage.googleapis.com/acme-logs");
    let request = server.join().unwrap();
    assert_eq!(
        request.target(),
        "GET /v1/projects/acme-prod:searchAllResources"
    );
    assert_eq!(request.token_claims()["iss"], CUSTOMER);
}

/// The error of a Resource Manager call that Google answers with `status` and `body`, with
/// `advise`.
async fn refused(status: u16, body: &str) -> String {
    let (url, _server) = serve_once(status, body);
    let app = sending_to("resourcemanager", &url);

    app.scope(async || {
        let customer = laravel_gcp::service_account(&customer_key()).await.unwrap();
        let projects = customer.resourcemanager_projects().await.unwrap();
        let error = projects
            .get_iam_policy()
            .set_resource("projects/acme-prod")
            .send()
            .await
            .advise()
            .unwrap_err();

        assert!(error.is::<laravel_gcp::gax::error::Error>(), "{error:?}");
        error.to_string()
    })
    .await
}

#[laravel::test]
async fn a_deleted_key_says_to_use_a_new_one() {
    let error = refused(
        401,
        r#"{"error": {"code": 401, "message": "Request had invalid authentication credentials.", "status": "UNAUTHENTICATED"}}"#,
    )
    .await;

    assert!(
        error.starts_with("Google refused the credentials, as it does a service account key that was deleted or disabled"),
        "{error}"
    );
    assert!(
        error.contains("create a new key for the account"),
        "{error}"
    );
    assert!(
        error.ends_with("Request had invalid authentication credentials."),
        "{error}"
    );
}

#[laravel::test]
async fn a_missing_permission_says_which_to_grant() {
    let error = refused(
        403,
        r#"{"error": {"code": 403, "message": "Permission 'resourcemanager.projects.getIamPolicy' denied on resource '//cloudresourcemanager.googleapis.com/projects/acme-prod' (or it may not exist).", "status": "PERMISSION_DENIED",
            "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "IAM_PERMISSION_DENIED", "domain": "cloudresourcemanager.googleapis.com", "metadata": {"permission": "resourcemanager.projects.getIamPolicy"}}]}}"#,
    )
    .await;

    assert!(
        error.starts_with(
            "the credentials' account lacks the `resourcemanager.projects.getIamPolicy` permission, or the resource doesn't exist: grant the account a role with it"
        ),
        "{error}"
    );
}

#[laravel::test]
async fn an_api_that_isnt_enabled_keeps_googles_own_advice() {
    let error = refused(
        403,
        r#"{"error": {"code": 403, "message": "Cloud Resource Manager API has not been used in project 1234 before or it is disabled. Enable it by visiting https://console.developers.google.com/apis/api/cloudresourcemanager.googleapis.com/overview?project=1234 then retry.", "status": "PERMISSION_DENIED",
            "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "SERVICE_DISABLED", "domain": "googleapis.com", "metadata": {"service": "cloudresourcemanager.googleapis.com"}}]}}"#,
    )
    .await;

    assert!(
        error.starts_with("the service reports an error with code PERMISSION_DENIED"),
        "{error}"
    );
    assert!(error.contains("Enable it by visiting"), "{error}");
}
