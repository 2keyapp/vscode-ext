//! JSON-RPC over stdio, one JSON object per line.
//!
//! Request:  `{"id": 1, "method": "status", "params": {}}`
//! Response: `{"id": 1, "result": …}` or `{"id": 1, "error": {"code", "message"}}`

use serde::Deserialize;
use serde_json::{json, Value};

use crate::authz;
use crate::config::Config;
use crate::device::{device_name, DeviceKey, LinkRequest};
use crate::error::{Result, RpcError};
use crate::licence::{licences_from_query, Licences};
use crate::machine::Machine;
use crate::session::Auth;
use crate::store::Store;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

pub struct App {
    cfg: Config,
    http: reqwest::Client,
    store: Store,
    device: DeviceKey,
    device_ski: String,
}

fn param<'a>(params: &'a Value, name: &str) -> Result<&'a str> {
    params[name]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| RpcError::new("BAD_PARAMS", format!("{name} is required")))
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl App {
    pub fn new(cfg: Config) -> Result<Self> {
        let store = Store::open(&cfg.state_dir)?;
        let device = DeviceKey::load_or_create(&store)?;
        let http = reqwest::Client::builder()
            .user_agent(concat!("os20-workbench/", env!("CARGO_PKG_VERSION")))
            .build()?;
        let device_ski = device.ski();
        Ok(Self {
            cfg,
            http,
            store,
            device,
            device_ski,
        })
    }

    fn auth(&self) -> Auth<'_> {
        Auth {
            cfg: &self.cfg,
            http: &self.http,
            store: &self.store,
        }
    }

    fn licences(&self) -> Licences<'_> {
        Licences {
            store: &self.store,
            public_key_pem: &self.cfg.licence_key_pem,
            device_ski: &self.device_ski,
        }
    }

    fn machine(&self) -> Machine<'_> {
        Machine {
            cfg: &self.cfg,
            store: &self.store,
        }
    }

    pub async fn handle(&self, req: Request) -> Value {
        match self.dispatch(&req.method, &req.params).await {
            Ok(result) => json!({ "id": req.id, "result": result }),
            Err(e) => json!({ "id": req.id, "error": { "code": e.code, "message": e.message } }),
        }
    }

    async fn dispatch(&self, method: &str, p: &Value) -> Result<Value> {
        match method {
            "status" => self.status().await,
            "auth.signInEmail" => {
                self.auth()
                    .sign_in_email(param(p, "email")?, param(p, "password")?)
                    .await
            }
            "auth.socialStart" => Ok(json!({
                "url": self.auth().social_start(param(p, "provider")?).await?
            })),
            "auth.complete" => self.auth().complete(param(p, "query")?).await,
            "auth.signOut" => {
                self.auth().sign_out().await?;
                Ok(Value::Null)
            }
            "licence.linkUrl" => {
                let name = device_name(p["deviceName"].as_str().unwrap_or("vscode"));
                Ok(json!({ "url": self.device.link_url(&LinkRequest {
                    billing_url: &self.cfg.billing_url,
                    host: &self.cfg.host,
                    offering: &self.cfg.offering,
                    device_name: &name,
                    return_uri: &self.cfg.licence_return_uri,
                }, now_unix()) }))
            }
            "licence.accept" => {
                let raw = match p["query"].as_str() {
                    Some(q) => licences_from_query(q).ok_or_else(|| {
                        RpcError::new("LICENCE_INVALID", "The link carried no licence.")
                    })?,
                    None => param(p, "licences")?.to_string(),
                };
                self.licences().accept(&raw)?;
                self.licences().summary(Some(&self.cfg.offering))
            }
            "licence.clear" => {
                self.licences().clear()?;
                Ok(Value::Null)
            }
            "machine.register" => {
                let account = p["account"].as_str().unwrap_or("me");
                let jwt = self.auth().billing_jwt(account).await?;
                self.machine()
                    .register(&jwt, param(p, "org")?, &device_name(param(p, "name")?))
                    .await
            }
            "machine.refresh" => self.machine().refresh().await,
            "machine.status" => self.machine().status(),
            "authz.check" => self.authz_check(p),
            "authz.profiles" => Ok(json!(authz::profiles())),
            "app.commands" => Ok(serde_json::to_value(os20_app::commands())?),
            "app.run" => self.run_command(param(p, "id")?, &p["params"]).await,
            other => Err(RpcError::new(
                "UNKNOWN_METHOD",
                format!("no method {other}"),
            )),
        }
    }

    async fn status(&self) -> Result<Value> {
        let user = match self.auth().session()? {
            None => Value::Null,
            Some(_) => self.auth().whoami().await.unwrap_or(Value::Null),
        };
        Ok(json!({
            "billingUrl": self.cfg.billing_url,
            "deviceSki": self.device_ski,
            "user": user,
            "licence": self.licences().summary(Some(&self.cfg.offering))?,
            "entitled": self.licences().holds(&self.cfg.offering)?,
            "machine": self.machine().status()?,
        }))
    }

    /// Grants from `profile` when given, else from the machine credential.
    fn authz_check(&self, p: &Value) -> Result<Value> {
        let grants = match p["profile"].as_str() {
            Some(profile) => authz::profile_grants(profile)?,
            None => {
                let credential = self.machine().credential()?.ok_or_else(|| {
                    RpcError::new("NO_CREDENTIAL", "This machine is not enrolled yet.")
                })?;
                authz::grants_from_credential(&credential.permissions)?
            }
        };
        authz::check(&grants, param(p, "action")?, &p["resource"])
    }

    async fn run_command(&self, id: &str, params: &Value) -> Result<Value> {
        let spec = os20_app::spec(id)
            .ok_or_else(|| RpcError::new("UNKNOWN_COMMAND", format!("no OS20 command {id}")))?;
        if !self.licences().holds(spec.offering)? {
            return Err(RpcError::new(
                "NOT_ENTITLED",
                "This device has no live OS20 licence. Use \"OS20: Get a licence\".",
            ));
        }
        // Advisory AuthZ: only when the machine holds a credential.
        if let (Some(action), Some(credential)) = (spec.action, self.machine().credential()?) {
            let grants = authz::grants_from_credential(&credential.permissions)?;
            let out = authz::check(&grants, action, &params["resource"])?;
            if out["allowed"] != true {
                return Err(RpcError::new(
                    "NOT_AUTHORIZED",
                    format!("{action} is not granted to this machine ({})", out["code"]),
                ));
            }
        }
        let summary = self.licences().summary(None)?;
        let caller = os20_app::Caller {
            email: summary["email"].as_str().map(str::to_string),
            organization: summary["organization"].as_str().map(str::to_string),
        };
        os20_app::run(id, &caller, params).map_err(|e| RpcError::new(e.code, e.message))
    }
}
