use google_cloud_auth::credentials::{
    AccessTokenCredentials, Builder, external_account, external_account_authorized_user,
    impersonated, service_account, user_account,
};
use google_cloud_auth::signer::Signer;
use laravel::Error;
use serde_json::Value;

/// Whether a key variable holds the key's JSON rather than a path to it.
pub(crate) fn is_json(key_file: &str) -> bool {
    key_file.trim_start().starts_with('{')
}

/// The key's JSON, read from the file unless `key_file` is the JSON itself.
pub(crate) fn read(key_file: &str) -> laravel::Result<Value> {
    let json = if is_json(key_file) {
        key_file.to_owned()
    } else {
        std::fs::read_to_string(key_file).map_err(|error| {
            Error::msg(format!(
                "the Google Cloud key file `{key_file}` can't be read: {error}"
            ))
        })?
    };

    // serde_json's syntax errors give a line and a column, never the text.
    serde_json::from_str(&json)
        .map_err(|error| Error::msg(format!("the Google Cloud key isn't JSON: {error}")))
}

/// The credentials of the key, and a signer when they can sign, or Application Default
/// Credentials without a key: `GOOGLE_APPLICATION_CREDENTIALS` in the process's environment, a
/// `gcloud auth application-default login`, or the metadata server.
///
/// It dispatches on the key's `type` as Application Default Credentials does, since
/// `google-cloud-auth` reads a key only from a file it finds itself.
pub(crate) fn load(
    key: Option<Value>,
) -> laravel::Result<(AccessTokenCredentials, Option<Signer>)> {
    let Some(key) = key else {
        let credentials = Builder::default().build_access_token_credentials()?;
        // A user's login can't sign.
        return Ok((credentials, Builder::default().build_signer().ok()));
    };

    Ok(match key["type"].as_str().unwrap_or("none") {
        "service_account" => (
            service_account::Builder::new(key.clone()).build_access_token_credentials()?,
            Some(service_account::Builder::new(key).build_signer()?),
        ),
        "impersonated_service_account" => (
            impersonated::Builder::new(key.clone()).build_access_token_credentials()?,
            Some(impersonated::Builder::new(key).build_signer()?),
        ),
        "authorized_user" => (
            user_account::Builder::new(key).build_access_token_credentials()?,
            None,
        ),
        "external_account" => (
            external_account::Builder::new(key).build_access_token_credentials()?,
            None,
        ),
        "external_account_authorized_user" => (
            external_account_authorized_user::Builder::new(key).build_access_token_credentials()?,
            None,
        ),
        other => {
            return Err(Error::msg(format!(
                "Google Cloud keys of type `{other}` aren't supported"
            )));
        }
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const RSA_KEY: &str = include_str!("../tests/fixtures/test-only-rsa.pem");

    pub(crate) fn service_account() -> Value {
        serde_json::json!({
            "type": "service_account",
            "client_email": "app@test-project.iam.gserviceaccount.com",
            "private_key_id": "test-key-1",
            "private_key": RSA_KEY,
            "project_id": "test-project",
        })
    }

    #[test]
    fn a_key_is_its_json_or_the_file_it_names() {
        let json = service_account().to_string();
        assert_eq!(read(&json).unwrap(), service_account());

        let path =
            std::env::temp_dir().join(format!("laravel-gcp-key-{}.json", std::process::id()));
        std::fs::write(&path, &json).unwrap();
        assert_eq!(read(path.to_str().unwrap()).unwrap(), service_account());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_key_that_cant_be_read_says_why_without_its_contents() {
        let error = read("/nonexistent/key.json").unwrap_err().to_string();
        assert!(
            error.contains("`/nonexistent/key.json` can't be read"),
            "{error}"
        );

        let error = read(r#"{"private_key": "test-private-key""#)
            .unwrap_err()
            .to_string();
        assert!(error.contains("isn't JSON"), "{error}");
        assert!(!error.contains("test-private-key"), "{error}");
    }

    #[laravel::test]
    async fn a_service_account_key_signs_as_its_account() {
        let (_, signer) = load(Some(service_account())).unwrap();

        let email = signer.unwrap().client_email().await.unwrap();
        assert_eq!(email, "app@test-project.iam.gserviceaccount.com");
    }

    #[laravel::test]
    async fn a_users_login_has_no_signer() {
        let (_, signer) = load(Some(serde_json::json!({
            "type": "authorized_user",
            "client_id": "test-client-id",
            "client_secret": "test-client-secret",
            "refresh_token": "test-refresh-token",
        })))
        .unwrap();

        assert!(signer.is_none());
    }

    #[laravel::test]
    async fn a_key_of_another_type_is_refused() {
        let error = load(Some(serde_json::json!({"type": "gdch_service_account"})))
            .unwrap_err()
            .to_string();

        assert!(
            error.contains("`gdch_service_account` aren't supported"),
            "{error}"
        );
    }
}
