use std::collections::HashMap;
use std::sync::{Arc, MutexGuard, PoisonError};

use google_cloud_gax::error::Error as SdkError;
use google_cloud_gax::error::rpc::{Code, StatusDetails};
use laravel::Error;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{Gcp, GcpConfig};

impl Gcp {
    /// The clients of the service account whose JSON key is `key`, such as a key a customer
    /// stored, with the key's project and this `Gcp`'s endpoints, emulators and tracing:
    ///
    /// ```no_run
    /// # #[cfg(feature = "resourcemanager")]
    /// # async fn example(gcp: &laravel_gcp::Gcp, key: &str) -> laravel::Result<()> {
    /// use laravel_gcp::Advise;
    /// use laravel_gcp::iam_policy::model::Binding;
    ///
    /// let customer = gcp.service_account(key).await?;
    /// let projects = customer.resourcemanager_projects().await?;
    ///
    /// let project = "projects/acme-prod";
    /// let mut policy = projects.get_iam_policy().set_resource(project).send().await.advise()?;
    /// policy.bindings.push(Binding::new().set_role("roles/viewer").set_members(["user:alice@acme.com"]));
    /// projects.set_iam_policy().set_resource(project).set_policy(policy).send().await.advise()?;
    /// # Ok(()) }
    /// ```
    ///
    /// The same key returns the same `Gcp`, from any request or job, so its clients and its
    /// token, which is refreshed before it expires, are shared. It's kept under the key's
    /// SHA-256, never the key, and its `Debug` output holds no key.
    ///
    /// # Errors
    ///
    /// Fails, saying what to store instead, when `key` isn't a service account's JSON key or its
    /// private key can't sign. It's never read as a path. Google checks the key only when a
    /// client calls it, so a deleted key fails there: [`Advise`] says what to do about it.
    pub async fn service_account(&self, key: &str) -> laravel::Result<Arc<Gcp>> {
        let hash: [u8; 32] = Sha256::digest(key).into();
        if let Some(gcp) = self.service_accounts().get(&hash) {
            return Ok(gcp.clone());
        }

        let config = GcpConfig {
            project: None,
            key_file: None,
            ..self.config.clone()
        };
        let gcp = Gcp::with_key(config, Some(parse(key)?))?;
        // The first token is signed on this machine, so a private key that can't sign fails here
        // rather than at every call. Its error can quote the key, so it's left out.
        if gcp.credentials().access_token().await.is_err() {
            return Err(unusable(
                "the service account key's `private_key` can't sign",
            ));
        }

        // ponytail: every key is kept for the life of the process. Evict idle ones if an
        // application holds many thousands.
        Ok(self
            .service_accounts()
            .entry(hash)
            .or_insert_with(|| Arc::new(gcp))
            .clone())
    }

    fn service_accounts(&self) -> MutexGuard<'_, HashMap<[u8; 32], Arc<Gcp>>> {
        self.service_accounts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The application's clients of the service account whose JSON key is `key`, as
/// [`Gcp::service_account`] returns them, for code that has no `Gcp` at hand:
///
/// ```no_run
/// # async fn example(key: &str) -> laravel::Result<()> {
/// let customer = laravel_gcp::service_account(key).await?;
/// # Ok(()) }
/// ```
///
/// # Errors
///
/// Fails when [`GcpServiceProvider`](crate::GcpServiceProvider) isn't registered, its own
/// credentials can't be loaded, or the key can't be used, as [`Gcp::service_account`] says.
///
/// # Panics
///
/// Panics outside the application, as [`laravel::resolve`] does.
pub async fn service_account(key: &str) -> laravel::Result<Arc<Gcp>> {
    laravel::resolve::<Gcp>().await?.service_account(key).await
}

/// The key's JSON, with what every service account key has, as Google Cloud downloads it.
fn parse(key: &str) -> laravel::Result<Value> {
    // serde_json's syntax errors give a line and a column, never the text.
    let key: Value = serde_json::from_str(key)
        .map_err(|error| unusable(format!("the service account key isn't JSON ({error})")))?;

    match key["type"].as_str() {
        Some("service_account") => {}
        Some(other) => {
            return Err(unusable(format!(
                "the key is of type `{other}`, not a service account key"
            )));
        }
        None => {
            return Err(unusable(
                "the key has no `type`, so it isn't a service account key",
            ));
        }
    }
    let fields = [
        "client_email",
        "private_key_id",
        "private_key",
        "project_id",
    ];
    if let Some(field) = fields
        .into_iter()
        .find(|field| key[field].as_str().is_none_or(str::is_empty))
    {
        return Err(unusable(format!(
            "the service account key has no `{field}`"
        )));
    }
    if let Some(universe) = key["universe_domain"]
        .as_str()
        .filter(|universe| *universe != "googleapis.com")
    {
        return Err(unusable(format!(
            "the service account key is for the universe `{universe}`, not `googleapis.com`"
        )));
    }

    Ok(key)
}

/// An error for a key that can't be used, which says what to store instead.
fn unusable(problem: impl std::fmt::Display) -> Error {
    Error::msg(format!(
        "{problem}: store the whole JSON key that Google Cloud's console downloads for the \
         service account, from IAM & Admin > Service Accounts > Keys > Add key"
    ))
}

/// What to do about an SDK call's error, for the errors Google gives credentials it refuses or an
/// account that lacks a permission. Call it on the call's result, before `?`:
///
/// ```no_run
/// # #[cfg(feature = "resourcemanager")]
/// # async fn example(customer: &laravel_gcp::Gcp) -> laravel::Result<()> {
/// use laravel_gcp::Advise;
///
/// let policy = customer
///     .resourcemanager_projects()
///     .await?
///     .get_iam_policy()
///     .set_resource("projects/acme-prod")
///     .send()
///     .await
///     .advise()?;
/// # Ok(()) }
/// ```
///
/// The advice goes in front of the SDK's error, as [`laravel::Error::context`] puts it, and the
/// error keeps its type. Other errors, such as an API that isn't enabled, whose message says what
/// to do already, pass through as they are.
pub trait Advise<T> {
    /// The result, with what to do in front of an error for refused credentials or a missing
    /// permission.
    ///
    /// # Errors
    ///
    /// Fails when the call failed.
    fn advise(self) -> laravel::Result<T>;
}

impl<T> Advise<T> for Result<T, SdkError> {
    #[track_caller]
    fn advise(self) -> laravel::Result<T> {
        match self {
            Ok(value) => Ok(value),
            Err(error) => {
                let advice = advice(&error);
                let error = Error::from(error);
                Err(match advice {
                    Some(advice) => error.context(advice),
                    None => error,
                })
            }
        }
    }
}

fn advice(error: &SdkError) -> Option<String> {
    let status = error.status()?;
    let info = status.details.iter().find_map(|detail| match detail {
        StatusDetails::ErrorInfo(info) => Some(info),
        _ => None,
    });

    match status.code {
        Code::Unauthenticated => Some(
            "Google refused the credentials, as it does a service account key that was deleted \
             or disabled, or whose service account was: create a new key for the account and use \
             it in place of this one"
                .to_owned(),
        ),
        // Google's other reasons, such as `SERVICE_DISABLED`, come with a message that says what
        // to do.
        Code::PermissionDenied
            if info.is_none_or(|info| info.reason == "IAM_PERMISSION_DENIED") =>
        {
            let permission = match info.and_then(|info| info.metadata.get("permission")) {
                Some(permission) => format!("the `{permission}` permission"),
                None => "a permission the call needs".to_owned(),
            };
            Some(format!(
                "the credentials' account lacks {permission}, or the resource doesn't exist: \
                 grant the account a role with it on the resource, or on a folder or \
                 organization above it"
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use laravel::testing::prelude::Application;

    use super::*;
    use crate::credentials::tests::service_account as app_key;

    const RSA_KEY: &str = include_str!("../tests/fixtures/test-only-rsa.pem");

    /// The application's `Gcp`, and the application, which installs the TLS provider that signs
    /// the tokens.
    fn gcp() -> (Gcp, Application) {
        let app = Application::configure()
            .for_testing(env!("CARGO_MANIFEST_DIR"))
            .create();

        (crate::gcp::tests::gcp(GcpConfig::default()), app)
    }

    /// A customer's key: the test RSA key, under an account and project of the customer's.
    fn customer(account: &str) -> Value {
        let mut key = app_key();
        key["client_email"] = format!("{account}@acme-prod.iam.gserviceaccount.com").into();
        key["project_id"] = "acme-prod".into();
        key
    }

    async fn email(gcp: &Gcp) -> String {
        gcp.signer().unwrap().client_email().await.unwrap()
    }

    #[laravel::test]
    async fn a_key_gets_the_same_clients_from_every_request_and_job() {
        let (app, _application) = gcp();
        let app = Arc::new(app);
        let key = customer("reqit").to_string();

        let jobs: Vec<_> = (0..8)
            .map(|_| {
                let (app, key) = (app.clone(), key.clone());
                tokio::spawn(async move { app.service_account(&key).await.unwrap() })
            })
            .collect();
        let customer = app.service_account(&key).await.unwrap();

        for job in jobs {
            assert!(Arc::ptr_eq(&job.await.unwrap(), &customer));
        }
        assert_eq!(app.service_accounts().len(), 1);
        assert_eq!(customer.project(), Some("acme-prod"));
        assert_eq!(
            email(&customer).await,
            "reqit@acme-prod.iam.gserviceaccount.com"
        );
    }

    #[laravel::test]
    async fn each_key_gets_clients_of_its_own() {
        let (app, _application) = gcp();
        let first = app
            .service_account(&customer("first").to_string())
            .await
            .unwrap();
        let second = app
            .service_account(&customer("second").to_string())
            .await
            .unwrap();
        // A key that claims the first's account and key ID with another private key.
        let mut forged = customer("first");
        forged["private_key"] = format!("{RSA_KEY}\n").into();
        let forged = app.service_account(&forged.to_string()).await.unwrap();

        assert!(!Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&first, &forged));
        assert_eq!(
            email(&first).await,
            "first@acme-prod.iam.gserviceaccount.com"
        );
        assert_eq!(
            email(&second).await,
            "second@acme-prod.iam.gserviceaccount.com"
        );
        assert_eq!(
            email(&app).await,
            "app@test-project.iam.gserviceaccount.com"
        );
        assert_eq!(app.project(), Some("test-project"));
    }

    #[laravel::test]
    async fn a_key_that_cant_be_used_says_what_to_store_without_quoting_it() {
        let (app, _application) = gcp();
        let mut no_private_key = customer("reqit");
        no_private_key["private_key"] = "".into();
        let mut one_line = customer("reqit");
        one_line["private_key"] = RSA_KEY.replace('\n', "").into();
        let mut other_universe = customer("reqit");
        other_universe["universe_domain"] = "example.com".into();
        let user_login = serde_json::json!({"type": "authorized_user", "refresh_token": "1//test"});

        for (key, problem) in [
            (
                "/etc/gcp/key.json".to_owned(),
                "the service account key isn't JSON",
            ),
            (r#"{"private_key": "-----BEGIN"#.to_owned(), "isn't JSON"),
            (
                user_login.to_string(),
                "the key is of type `authorized_user`",
            ),
            ("[]".to_owned(), "the key has no `type`"),
            (no_private_key.to_string(), "has no `private_key`"),
            (other_universe.to_string(), "for the universe `example.com`"),
            (one_line.to_string(), "`private_key` can't sign"),
        ] {
            let error = app.service_account(&key).await.unwrap_err().to_string();

            assert!(error.contains(problem), "{error}");
            assert!(error.ends_with("Keys > Add key"), "{error}");
            for secret in ["BEGIN", "1//test", &RSA_KEY.lines().nth(1).unwrap()[..16]] {
                assert!(!error.contains(secret), "{error}");
            }
        }
        assert!(app.service_accounts().is_empty());
    }

    #[laravel::test]
    async fn no_key_shows_in_debug_output() {
        let (app, _application) = gcp();
        let customer = app
            .service_account(&customer("reqit").to_string())
            .await
            .unwrap();
        let key_line = RSA_KEY.lines().nth(1).unwrap();

        for debug in [format!("{app:?}"), format!("{customer:?}")] {
            assert!(!debug.contains("PRIVATE KEY"), "{debug}");
            assert!(!debug.contains(key_line), "{debug}");
        }
    }
}
