//! Human sign-in against billing's Better Auth (`/api/auth`).
//!
//! * Browser (production): `sign-in/social` with a `vscode://…/auth` callback.
//!   Billing's native-auth plugin appends the session cookie to that deep link
//!   (`AUTH_FLUTTER_DEEP_LINK_SCHEMES` must list `vscode://`).
//! * Email + password: for test instances that have it enabled.
//!
//! The session is stored with the SDK's `StoredSession`, so `dp-rust-sdk`
//! calls (machine enrollment) use the same credential.

use dp_rust_sdk::{delete_session, load_session, save_session, SessionTransport, StoredSession};
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, COOKIE, ORIGIN};
use serde_json::{json, Value};

use crate::config::Config;
use crate::error::{Result, RpcError};
use crate::store::Store;

const SESSION_COOKIE: &str = "better-auth.session_token=";

pub struct Auth<'a> {
    pub cfg: &'a Config,
    pub http: &'a reqwest::Client,
    pub store: &'a Store,
}

impl Auth<'_> {
    pub fn session(&self) -> Result<Option<StoredSession>> {
        Ok(load_session(&self.store.keys)?)
    }

    fn require_session(&self) -> Result<StoredSession> {
        self.session()?
            .ok_or_else(|| RpcError::new("NOT_SIGNED_IN", "Sign in to OS20 first."))
    }

    fn session_headers(session: &StoredSession) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        // A signed bearer token may end in `=`; go by the transport.
        let auth = session.to_client_auth();
        let (name, value) = match session.transport {
            SessionTransport::Cookie => (COOKIE, auth),
            SessionTransport::Bearer => (AUTHORIZATION, format!("Bearer {auth}")),
        };
        headers.insert(
            name,
            HeaderValue::from_str(&value)
                .map_err(|_| RpcError::new("SESSION", "stored session is not a valid header"))?,
        );
        Ok(headers)
    }

    fn origin(&self) -> Result<HeaderValue> {
        HeaderValue::from_str(&self.cfg.billing_url)
            .map_err(|_| RpcError::new("CONFIG", "billing URL is not a valid origin"))
    }

    pub async fn sign_in_email(&self, email: &str, password: &str) -> Result<Value> {
        let res = self
            .http
            .post(format!("{}/sign-in/email", self.cfg.auth_url()))
            .header(ORIGIN, self.origin()?)
            .json(&json!({ "email": email, "password": password }))
            .send()
            .await?;
        if !res.status().is_success() {
            return Err(http_error("SIGN_IN_FAILED", res).await);
        }
        let header_token = res
            .headers()
            .get("set-auth-token")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body: Value = res.json().await?;
        let token = header_token
            .or_else(|| body["token"].as_str().map(str::to_string))
            .ok_or_else(|| RpcError::new("SIGN_IN_FAILED", "billing returned no session token"))?;
        save_session(
            &self.store.keys,
            &StoredSession::from_device_token(&token, None),
        )?;
        self.whoami().await
    }

    /// Starts browser sign-in. Returns the URL to open: billing's proxy sets
    /// the OAuth state cookie in the browser, then goes to the provider.
    pub async fn social_start(&self, provider: &str) -> Result<String> {
        let res = self
            .http
            .post(format!("{}/sign-in/social", self.cfg.auth_url()))
            .header(ORIGIN, self.origin()?)
            .json(&json!({
                "provider": provider,
                "callbackURL": self.cfg.auth_return_uri,
                "disableRedirect": true,
            }))
            .send()
            .await?;
        if !res.status().is_success() {
            return Err(http_error("SIGN_IN_FAILED", res).await);
        }
        let body: Value = res.json().await?;
        let provider_url = body["url"]
            .as_str()
            .ok_or_else(|| RpcError::new("SIGN_IN_FAILED", "billing returned no sign-in URL"))?;
        let mut proxy = url::Url::parse(&format!(
            "{}/flutter-authorization-proxy",
            self.cfg.auth_url()
        ))
        .map_err(|e| RpcError::new("CONFIG", e.to_string()))?;
        proxy
            .query_pairs_mut()
            .append_pair("authorizationURL", provider_url);
        Ok(proxy.into())
    }

    /// Finishes browser sign-in from the deep link's query (`cookie=…`).
    pub async fn complete(&self, query: &str) -> Result<Value> {
        let cookie = url::form_urlencoded::parse(query.as_bytes())
            .find(|(k, _)| k == "cookie")
            .map(|(_, v)| v.into_owned())
            .ok_or_else(|| RpcError::new("SIGN_IN_FAILED", "callback has no session"))?;
        let session_cookie = session_cookie(&cookie)
            .ok_or_else(|| RpcError::new("SIGN_IN_FAILED", "callback has no session cookie"))?;
        save_session(
            &self.store.keys,
            &StoredSession::from_pasted(&session_cookie)?,
        )?;
        self.whoami().await
    }

    pub async fn whoami(&self) -> Result<Value> {
        let session = self.require_session()?;
        let res = self
            .http
            .get(format!("{}/get-session", self.cfg.auth_url()))
            .headers(Self::session_headers(&session)?)
            .send()
            .await?;
        if !res.status().is_success() {
            return Err(http_error("SESSION", res).await);
        }
        let body: Value = res.json().await?;
        if body.is_null() {
            return Err(RpcError::new(
                "NOT_SIGNED_IN",
                "The session has ended. Sign in again.",
            ));
        }
        Ok(json!({
            "email": body["user"]["email"],
            "name": body["user"]["name"],
        }))
    }

    /// Binds the session to a billing account by slug (`me` = personal,
    /// else the organization's slug). The API token is minted for it.
    pub async fn bind_account(&self, slug: &str) -> Result<()> {
        let session = self.require_session()?;
        let res = self
            .http
            .post(format!("{}/organization/bind", self.cfg.auth_url()))
            .header(ORIGIN, self.origin()?)
            .headers(Self::session_headers(&session)?)
            .json(&json!({ "slug": slug }))
            .send()
            .await?;
        if !res.status().is_success() {
            return Err(http_error("ACCOUNT", res).await);
        }
        Ok(())
    }

    /// Billing API JWT (`GET /api/auth/token`) for `account`: carries org,
    /// paying party and member, which Machine AuthN needs.
    pub async fn billing_jwt(&self, account: &str) -> Result<String> {
        self.bind_account(account).await?;
        let session = self.require_session()?;
        let res = self
            .http
            .get(format!("{}/token", self.cfg.auth_url()))
            .headers(Self::session_headers(&session)?)
            .send()
            .await?;
        if !res.status().is_success() {
            return Err(http_error("TOKEN", res).await);
        }
        let body: Value = res.json().await?;
        body["token"]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| RpcError::new("TOKEN", "billing returned no API token"))
    }

    pub async fn sign_out(&self) -> Result<()> {
        if let Some(session) = self.session()? {
            // Best effort: the local session goes either way.
            let _ = self
                .http
                .post(format!("{}/sign-out", self.cfg.auth_url()))
                .header(ORIGIN, self.origin()?)
                .headers(Self::session_headers(&session)?)
                .json(&json!({}))
                .send()
                .await;
        }
        Ok(delete_session(&self.store.keys)?)
    }
}

/// `better-auth.session_token=…` out of a Set-Cookie header (one or more
/// cookies, `__Secure-` prefixed or not).
pub fn session_cookie(set_cookie: &str) -> Option<String> {
    let start = set_cookie.find(SESSION_COOKIE)?;
    let prefix_start = set_cookie[..start]
        .rfind("__Secure-")
        .filter(|i| *i + "__Secure-".len() == start)
        .unwrap_or(start);
    let rest = &set_cookie[prefix_start..];
    let end = rest.find(';').unwrap_or(rest.len());
    let cookie = rest[..end].trim();
    (cookie.len() > SESSION_COOKIE.len()).then(|| cookie.to_string())
}

pub async fn http_error(code: &str, res: reqwest::Response) -> RpcError {
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    let message = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| {
            v["message"]
                .as_str()
                .or_else(|| v["error"]["message"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| text.chars().take(300).collect());
    RpcError::new(code, format!("billing answered {status}: {message}"))
}

#[cfg(test)]
mod tests {
    use super::session_cookie;

    #[test]
    fn finds_the_session_cookie() {
        assert_eq!(
            session_cookie("better-auth.session_token=abc.def; Path=/; HttpOnly").as_deref(),
            Some("better-auth.session_token=abc.def")
        );
        assert_eq!(
            session_cookie(
                "__Secure-better-auth.state=x; Path=/, __Secure-better-auth.session_token=t.s; Secure"
            )
            .as_deref(),
            Some("__Secure-better-auth.session_token=t.s")
        );
        assert_eq!(session_cookie("other=1"), None);
        assert_eq!(
            session_cookie("better-auth.session_token=; Max-Age=0"),
            None
        );
    }
}
