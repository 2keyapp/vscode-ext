//! Local (advisory) AuthZ with the same algebra as the server PEP.
//!
//! Grants come from this machine's CapabilityCredential, or, for trying the
//! catalog out, from one of its profiles. The OS20 catalog is bundled
//! (`assets/os20-catalog.json`, from `@2key/catalog-os20`). A local allow only
//! decides what the UI offers: the OS20 server always re-checks.

use std::collections::HashMap;
use std::sync::OnceLock;

use dp_rust::authorize::Capability as Grant;
use dp_rust::{authorize, AuthzOutcome, Catalog};
use serde_json::{json, Value};

use crate::error::{Result, RpcError};

const OS20_CATALOG_JSON: &str = include_str!("../assets/os20-catalog.json");

fn catalog_json() -> &'static Value {
    static CATALOG: OnceLock<Value> = OnceLock::new();
    CATALOG
        .get_or_init(|| serde_json::from_str(OS20_CATALOG_JSON).expect("bundled catalog is JSON"))
}

pub fn catalog() -> Result<Catalog> {
    Ok(serde_json::from_value(catalog_json().clone())?)
}

/// Grants of a catalog profile (`package_maintainer`, `auditor`, …).
pub fn profile_grants(profile: &str) -> Result<Vec<Grant>> {
    let profiles = catalog_json()["profiles"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let found = profiles
        .into_iter()
        .find(|p| p["profile"] == profile)
        .ok_or_else(|| RpcError::new("UNKNOWN_PROFILE", format!("no profile {profile}")))?;
    Ok(serde_json::from_value(found["permissions"].clone())?)
}

pub fn profiles() -> Vec<String> {
    catalog_json()["profiles"]
        .as_array()
        .map(|ps| {
            ps.iter()
                .filter_map(|p| p["profile"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Converts credential capabilities to the algebra's grant type.
pub fn grants_from_credential(permissions: &[dp_rust::Capability]) -> Result<Vec<Grant>> {
    Ok(serde_json::from_value(serde_json::to_value(permissions)?)?)
}

pub fn check(grants: &[Grant], action: &str, resource: &Value) -> Result<Value> {
    let resource: HashMap<String, Value> = match resource {
        Value::Null => HashMap::new(),
        other => serde_json::from_value(other.clone())?,
    };
    let outcome = authorize(grants, action, &resource, &catalog()?);
    Ok(match outcome {
        AuthzOutcome::Ok => json!({ "allowed": true }),
        AuthzOutcome::Denied { code } => json!({ "allowed": false, "code": code }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_loads() {
        let c = catalog().unwrap();
        assert_eq!(c.service_id, "os20");
        assert!(c.actions.iter().any(|a| a.action == "package.publish"));
        assert!(profiles().contains(&"auditor".to_string()));
    }

    #[test]
    fn auditor_reads_but_cannot_publish() {
        let grants = profile_grants("auditor").unwrap();
        let resource = json!({ "org": "@acme", "resource": "@acme/turbofan" });
        assert_eq!(check(&grants, "read", &resource).unwrap()["allowed"], true);
        assert_eq!(
            check(&grants, "package.publish", &resource).unwrap()["allowed"],
            false
        );
    }

    #[test]
    fn unknown_action_is_denied() {
        let grants = profile_grants("organization_owner").unwrap();
        let out = check(&grants, "no.such.action", &Value::Null).unwrap();
        assert_eq!(out["code"], "UNKNOWN_ACTION");
    }
}
