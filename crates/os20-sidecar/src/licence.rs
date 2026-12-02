//! Signed licences from billing: verified offline with the tenant's licence
//! public key and bound to this device's SKI. The licence, not a server call,
//! is what unlocks the Workbench, so it keeps working offline until expiry.

use serde_json::{json, Value};
use two_key_core::{Clock, LicensePayload, LicenseVerifier, SystemClock, VerifyOutcome};

use crate::error::{Result, RpcError};
use crate::store::{Store, LICENCES};

pub struct Licences<'a> {
    pub store: &'a Store,
    pub public_key_pem: &'a str,
    pub device_ski: &'a str,
}

impl Licences<'_> {
    fn verifier(&self) -> Result<LicenseVerifier> {
        Ok(LicenseVerifier::from_pem(self.public_key_pem)?)
    }

    fn verify(&self, verifier: &LicenseVerifier, token: &str) -> Result<LicensePayload> {
        match verifier.verify_and_decode_for_device(token, &SystemClock, Some(self.device_ski)) {
            VerifyOutcome::Success(payload) => Ok(payload),
            VerifyOutcome::Failure { code, message } => Err(RpcError::new(
                "LICENCE_INVALID",
                format!("{code:?}: {message}"),
            )),
        }
    }

    /// Verifies and stores licences (replacing the old set). Accepts one or
    /// more JWS, separated by commas, whitespace or newlines.
    pub fn accept(&self, raw: &str) -> Result<Value> {
        let verifier = self.verifier()?;
        let tokens: Vec<String> = raw
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        if tokens.is_empty() {
            return Err(RpcError::new("LICENCE_INVALID", "No licence was given."));
        }
        for token in &tokens {
            self.verify(&verifier, token)?;
        }
        self.store.save_json(LICENCES, &tokens)?;
        self.summary(None)
    }

    pub fn clear(&self) -> Result<()> {
        self.store.delete(LICENCES)
    }

    /// Live view of the stored licences; expired ones are skipped.
    fn payloads(&self) -> Result<Vec<LicensePayload>> {
        let tokens: Vec<String> = self.store.load_json(LICENCES)?.unwrap_or_default();
        let verifier = self.verifier()?;
        Ok(tokens
            .iter()
            .filter_map(|t| self.verify(&verifier, t).ok())
            .collect())
    }

    /// True when a live subscription grants `offering` on this device.
    pub fn holds(&self, offering: &str) -> Result<bool> {
        let now = SystemClock.unix_seconds();
        Ok(self.payloads()?.iter().any(|p| {
            p.subscriptions
                .iter()
                .any(|s| s.is_live_at(now) && s.offerings.get(offering).copied().unwrap_or(0) > 0)
        }))
    }

    pub fn summary(&self, offering: Option<&str>) -> Result<Value> {
        let payloads = self.payloads()?;
        let Some(merged) = LicensePayload::merge(&payloads) else {
            return Ok(Value::Null);
        };
        let now = SystemClock.unix_seconds();
        let subscriptions: Vec<Value> = merged
            .subscriptions
            .iter()
            .map(|s| {
                json!({
                    "plan": s.plan.name,
                    "planCode": s.plan.code,
                    "interval": s.billing_interval,
                    "status": s.status,
                    "live": s.is_live_at(now),
                    "validUntil": s.valid_until_unix,
                    "offerings": s.offerings,
                })
            })
            .collect();
        Ok(json!({
            "email": merged.using_party.email,
            "organization": merged.paying_party.organization_name,
            "expiresAt": merged.expires_at_unix,
            "subscriptions": subscriptions,
            "holds": match offering {
                Some(o) => Value::Bool(self.holds(o)?),
                None => Value::Null,
            },
        }))
    }
}

/// Licences from the portal's deep link (`?link=…&licenses=a.b.c,d.e.f`).
pub fn licences_from_query(query: &str) -> Option<String> {
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(k, _)| k == "licenses")
        .map(|(_, v)| v.into_owned())
        .filter(|v| !v.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::licences_from_query;

    #[test]
    fn reads_licences_from_the_deep_link() {
        assert_eq!(
            licences_from_query("link=L1&licenses=a.b.c%2Cd.e.f").as_deref(),
            Some("a.b.c,d.e.f")
        );
        assert_eq!(licences_from_query("link=L1"), None);
    }
}
