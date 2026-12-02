//! Local state under the extension's storage directory. Uses the SDK's
//! `FileKeyStore` (0600 files) so machine keys, session and licences share
//! one place and one permission model.

use dp_rust_sdk::{FileKeyStore, KeyStore};
use serde::{de::DeserializeOwned, Serialize};

use crate::error::Result;

pub const DEVICE_KEY: &str = "os20/device.key";
pub const LICENCES: &str = "os20/licences.json";

pub struct Store {
    pub keys: FileKeyStore,
}

impl Store {
    pub fn open(root: &std::path::Path) -> Result<Self> {
        Ok(Self {
            keys: FileKeyStore::open(root)?,
        })
    }

    pub fn load_json<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        match self.keys.load_string(key)? {
            None => Ok(None),
            Some(raw) => Ok(Some(serde_json::from_str(&raw)?)),
        }
    }

    pub fn save_json<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        Ok(self
            .keys
            .save_string(key, &serde_json::to_string_pretty(value)?)?)
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        if self.keys.exists(key)? {
            self.keys.secure_delete(key)?;
        }
        Ok(())
    }
}
