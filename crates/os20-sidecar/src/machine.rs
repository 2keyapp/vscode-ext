//! Machine AuthN: this VS Code install as a 2key machine.
//!
//! `register` makes an Ed25519 machine key and CSR (the key stays here) and
//! files an enrollment with billing under the signed-in member. The org owner
//! approves it (`two-key`/`dp-cli csr approve`); `refresh` then pulls the
//! Platform-endorsed certificate and the signed CapabilityCredential.

use std::time::Duration;

use dp_rust::CapabilityCredential;
use dp_rust_sdk::{
    enroll_machine, keys, load_state, pull_enrollment, DpClient, EnrollParams, KeyAlgo, KeyStore,
    MachineKind,
};
use serde_json::{json, Value};

use crate::config::Config;
use crate::error::{Result, RpcError};
use crate::store::Store;

const USER_AGENT: &str = concat!("os20-workbench/", env!("CARGO_PKG_VERSION"));
/// Billing's machine id separator: `<name>--<org>`.
const SEPARATOR: &str = "--";

/// Machine state for the extension, without the pull token (a bearer secret
/// that only this helper needs).
fn public_state(state: &impl serde::Serialize) -> Result<Value> {
    let mut value = serde_json::to_value(state)?;
    if let Some(map) = value.as_object_mut() {
        map.remove("pullToken");
        map.remove("pull_token");
    }
    Ok(value)
}

pub struct Machine<'a> {
    pub cfg: &'a Config,
    pub store: &'a Store,
}

impl Machine<'_> {
    fn client(&self, billing_jwt: Option<&str>) -> DpClient {
        let client = DpClient::new(&self.cfg.api_url()).with_user_agent(USER_AGENT);
        match billing_jwt {
            Some(jwt) => client.with_auth(jwt),
            None => client,
        }
    }

    pub async fn register(&self, billing_jwt: &str, org: &str, name: &str) -> Result<Value> {
        let state = enroll_machine(
            &self.client(Some(billing_jwt)),
            &self.store.keys,
            EnrollParams {
                entity_id: org.to_string(),
                machine_name: name.to_string(),
                // A workstation connects out to OS20 services.
                kind: MachineKind::Source,
                key_algo: KeyAlgo::Ed25519,
                wait: false,
                wait_interval: Duration::from_secs(5),
                separator: SEPARATOR.to_string(),
                instant: false,
                invite_token: None,
            },
        )
        .await?;
        public_state(&state)
    }

    /// Pulls the enrollment: pending, rejected, or the issued certificate.
    pub async fn refresh(&self) -> Result<Value> {
        let state = pull_enrollment(&self.client(None), &self.store.keys).await?;
        public_state(&state)
    }

    pub fn status(&self) -> Result<Value> {
        let Some(state) = load_state(&self.store.keys)? else {
            return Ok(Value::Null);
        };
        let credential = self.credential()?;
        Ok(json!({
            "state": public_state(&state)?,
            "hasCertificate": self.store.keys.exists(keys::PLATFORM_ENDORSED)?
                || self.store.keys.exists(keys::MACHINE_CRT)?,
            "credential": credential.map(|c| json!({
                "entityId": c.entity_id,
                "ski": c.ski,
                "notAfter": c.not_after,
                "permissions": c.permissions.len(),
            })),
        }))
    }

    pub fn credential(&self) -> Result<Option<CapabilityCredential>> {
        match self.store.keys.load_string(keys::CREDENTIAL)? {
            None => Ok(None),
            Some(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|e| RpcError::new("CREDENTIAL", format!("stored credential: {e}"))),
        }
    }
}
