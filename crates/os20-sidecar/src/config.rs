//! Settings the extension passes on the command line. Nothing is compiled in
//! except defaults, so one build serves the local test billing and
//! os20-billing.t.2key.app.

use std::path::PathBuf;

use crate::error::{Result, RpcError};

#[derive(Debug, Clone)]
pub struct Config {
    /// Billing origin, e.g. `https://os20-billing.t.2key.app` (no trailing slash).
    pub billing_url: String,
    /// Where keys, session and licences live (VS Code global storage).
    pub state_dir: PathBuf,
    /// PEM of the billing licence public key (SPKI, P-256).
    pub licence_key_pem: String,
    /// Catalog host this app sells under (`hosts.json` key).
    pub host: String,
    /// Offering a licence must hold to use the Workbench.
    pub offering: String,
    /// Deep link the portal opens with the licence (`vscode://…/license`).
    pub licence_return_uri: String,
    /// Deep link billing redirects to after browser sign-in (`vscode://…/auth`).
    pub auth_return_uri: String,
}

impl Config {
    pub fn api_url(&self) -> String {
        format!("{}/api/v1", self.billing_url)
    }

    pub fn auth_url(&self) -> String {
        format!("{}/api/auth", self.billing_url)
    }

    /// `--name value` pairs; unknown flags are refused.
    pub fn from_args(args: impl IntoIterator<Item = String>) -> Result<Self> {
        let mut billing_url = None;
        let mut state_dir = None;
        let mut licence_key_file = None;
        let mut host = "vscode".to_string();
        let mut offering = "workbench".to_string();
        let mut licence_return_uri = "vscode://2key.os20-workbench/license".to_string();
        let mut auth_return_uri = "vscode://2key.os20-workbench/auth".to_string();

        let mut it = args.into_iter();
        while let Some(flag) = it.next() {
            let value = it
                .next()
                .ok_or_else(|| RpcError::new("CONFIG", format!("{flag} needs a value")))?;
            match flag.as_str() {
                "--billing-url" => billing_url = Some(value.trim_end_matches('/').to_string()),
                "--state-dir" => state_dir = Some(PathBuf::from(value)),
                "--licence-key-file" => licence_key_file = Some(PathBuf::from(value)),
                "--host" => host = value,
                "--offering" => offering = value,
                "--licence-return-uri" => licence_return_uri = value,
                "--auth-return-uri" => auth_return_uri = value,
                other => return Err(RpcError::new("CONFIG", format!("unknown flag {other}"))),
            }
        }

        let need = |name: &str| RpcError::new("CONFIG", format!("{name} is required"));
        let licence_key_file = licence_key_file.ok_or_else(|| need("--licence-key-file"))?;
        let licence_key_pem = std::fs::read_to_string(&licence_key_file).map_err(|e| {
            RpcError::new(
                "CONFIG",
                format!("cannot read {}: {e}", licence_key_file.display()),
            )
        })?;
        Ok(Self {
            billing_url: billing_url.ok_or_else(|| need("--billing-url"))?,
            state_dir: state_dir.ok_or_else(|| need("--state-dir"))?,
            licence_key_pem,
            host,
            offering,
            licence_return_uri,
            auth_return_uri,
        })
    }
}
