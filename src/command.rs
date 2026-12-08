use laravel::console::{Console, command};
use laravel::container::Inject;
use laravel::http::client::Client;
use serde_json::Value;

use crate::Gcp;

/// Google's endpoint that says whose an access token is.
const TOKEN_INFO: &str = "https://oauth2.googleapis.com/tokeninfo";

/// Print the Google Cloud project and the principal that the application's credentials belong to
#[command("gcp:whoami")]
pub async fn whoami(console: &mut Console, gcp: Inject<Gcp>) -> u8 {
    match principal(&gcp).await {
        Ok(principal) => {
            let project = gcp.project().unwrap_or("none, set GOOGLE_CLOUD_PROJECT");
            console.line(format!("Project: {project}"));
            console.line(format!("Principal: {principal}"));
            0
        }
        Err(error) => {
            console.error(format!(
                "The Google Cloud credentials couldn't be checked: {error}"
            ));
            1
        }
    }
}

/// The account the credentials act as, once they've fetched a token: the signer's account, or
/// for a user's or a federated identity's token, the account Google's token info gives.
async fn principal(gcp: &Gcp) -> laravel::Result<String> {
    let token = gcp.credentials().access_token().await?;
    if let Some(signer) = gcp.signer() {
        return Ok(signer.client_email().await?);
    }

    // The token goes in the body, which Laravel's HTTP client neither traces nor logs. Its own
    // client, as the clients' requests aren't the application's, so no `before_sending` hook sees
    // the token.
    let info: Value = Client::new()
        .post(TOKEN_INFO)
        .form([("access_token", token.token)])
        .ensure_successful()
        .send()
        .await?
        .json()?;
    let principal = info.get("email").or_else(|| info.get("sub"));

    Ok(principal
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_owned())
}
