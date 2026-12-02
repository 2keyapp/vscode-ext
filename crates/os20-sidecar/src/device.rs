//! The device key and the signed device link (billing `/link?d=…&s=…`).
//!
//! The key is Ed25519 and never leaves this machine. Its RFC 7638 thumbprint
//! is the SKI billing writes into the licence; the licence only verifies here
//! when it lists this SKI.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ed25519_dalek::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::error::{Result, RpcError};
use crate::store::{Store, DEVICE_KEY};

pub const LINK_PURPOSE: &str = "2key-license-bind-v1";

pub struct DeviceKey {
    signing: SigningKey,
}

impl DeviceKey {
    pub fn load_or_create(store: &Store) -> Result<Self> {
        use dp_rust_sdk::KeyStore;
        if let Some(pem) = store.keys.load_string(DEVICE_KEY)? {
            let signing = SigningKey::from_pkcs8_pem(&pem)
                .map_err(|e| RpcError::new("DEVICE_KEY", e.to_string()))?;
            return Ok(Self { signing });
        }
        let signing = SigningKey::generate(&mut rand_core::OsRng);
        let pem = signing
            .to_pkcs8_pem(Default::default())
            .map_err(|e| RpcError::new("DEVICE_KEY", e.to_string()))?;
        store.keys.save_string(DEVICE_KEY, &pem)?;
        Ok(Self { signing })
    }

    fn x(&self) -> String {
        B64.encode(self.signing.verifying_key().as_bytes())
    }

    pub fn public_jwk(&self) -> Value {
        json!({ "kty": "OKP", "crv": "Ed25519", "x": self.x() })
    }

    /// RFC 7638 thumbprint (SHA-256, base64url): members in lexical order.
    pub fn ski(&self) -> String {
        let canonical = format!(r#"{{"crv":"Ed25519","kty":"OKP","x":"{}"}}"#, self.x());
        B64.encode(Sha256::digest(canonical.as_bytes()))
    }

    /// Billing URL that opens the portal for this device. The statement is
    /// signed, so billing trusts its `return` URI.
    pub fn link_url(&self, link: &LinkRequest<'_>, now_unix: i64) -> String {
        let statement = json!({
            "v": 1,
            "purpose": LINK_PURPOSE,
            "jwk": self.public_jwk(),
            "ski": self.ski(),
            "name": link.device_name,
            "platform": "desktop",
            "host": link.host,
            "cart": {
                "ownedAddonCodes": [],
                "selectedShopSlugs": [link.offering],
                "selectedAddonCodes": [link.offering],
            },
            "iat": now_unix,
            "return": link.return_uri,
        });
        let bytes = statement.to_string().into_bytes();
        let signature = self.signing.sign(&bytes);
        format!(
            "{}/link?d={}&s={}",
            link.billing_url,
            B64.encode(&bytes),
            B64.encode(signature.to_bytes())
        )
    }
}

pub struct LinkRequest<'a> {
    pub billing_url: &'a str,
    pub host: &'a str,
    pub offering: &'a str,
    pub device_name: &'a str,
    pub return_uri: &'a str,
}

/// A device name billing accepts: 1–15 of A–Z, 0–9, hyphen.
pub fn device_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    let name: String = trimmed.chars().take(15).collect();
    let name = name.trim_end_matches('-').to_string();
    if name.is_empty() {
        "vscode".to_string()
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, Verifier};

    fn temp_store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    #[test]
    fn key_is_created_once_and_reloaded() {
        let (_dir, store) = temp_store();
        let a = DeviceKey::load_or_create(&store).unwrap();
        let b = DeviceKey::load_or_create(&store).unwrap();
        assert_eq!(a.ski(), b.ski());
        assert_eq!(a.ski().len(), 43);
    }

    #[test]
    fn link_statement_is_signed_by_the_device_key() {
        let (_dir, store) = temp_store();
        let key = DeviceKey::load_or_create(&store).unwrap();
        let url = key.link_url(
            &LinkRequest {
                billing_url: "http://localhost:3200",
                host: "vscode",
                offering: "workbench",
                device_name: "dev-box",
                return_uri: "vscode://2key.os20-workbench/license",
            },
            1_800_000_000,
        );
        let query = url.split_once("/link?").unwrap().1;
        let mut d = "";
        let mut s = "";
        for pair in query.split('&') {
            match pair.split_once('=').unwrap() {
                ("d", v) => d = v,
                ("s", v) => s = v,
                _ => {}
            }
        }
        let bytes = B64.decode(d).unwrap();
        let sig = Signature::from_slice(&B64.decode(s).unwrap()).unwrap();
        key.signing.verifying_key().verify(&bytes, &sig).unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["purpose"], LINK_PURPOSE);
        assert_eq!(body["ski"], key.ski());
        assert_eq!(body["return"], "vscode://2key.os20-workbench/license");
    }

    #[test]
    fn device_names_fit_billing_rules() {
        assert_eq!(device_name("my_laptop.local"), "my-laptop-local");
        assert_eq!(device_name("a-very-long-hostname-here"), "a-very-long-hos");
        assert_eq!(device_name("___"), "vscode");
    }
}
