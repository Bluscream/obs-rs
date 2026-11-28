//! Secrets (passwords, tokens) in the operating system's credential store:
//! Windows Credential Manager, or the Secret Service (GNOME Keyring, the
//! KDE wallet) on Linux. Nothing secret ever reaches a file or the log.
//!
//! Each plugin uses its own `service` name; entries are keyed by an
//! account string the plugin chooses (for example `user@server`).
//!
//! ```no_run
//! let store = obs_rs::secret::Store::new("my-plugin");
//! store.set("admin@http://example.com", "hunter2")?;
//! let password = store.get("admin@http://example.com")?;
//! # Ok::<(), obs_rs::secret::Error>(())
//! ```

use std::sync::Once;

/// Why the credential store could not be used.
#[derive(Debug, thiserror::Error)]
#[error("credential store: {0}")]
pub struct Error(#[from] keyring_core::Error);

/// Where a plugin keeps its secrets.
#[derive(Debug, Clone)]
pub struct Store {
    service: String,
}

static INIT: Once = Once::new();

/// Selects the platform's credential store the first time it is needed and
/// logs which one (or why none).
fn init() {
    INIT.call_once(|| match platform::store() {
        Ok(store) => {
            keyring_core::set_default_store(store);
            log::info!("[obs-rs] secrets go to {}", platform::NAME);
        }
        Err(err) => log::warn!("[obs-rs] no credential store ({}): {err}", platform::NAME),
    });
}

impl Store {
    /// Secrets of `service` (usually the plugin's name).
    pub fn new(service: impl Into<String>) -> Self {
        init();
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring_core::Entry, Error> {
        Ok(keyring_core::Entry::new(&self.service, account)?)
    }

    /// The secret stored for `account`, or `None`.
    ///
    /// # Errors
    ///
    /// The store is unavailable or refused access.
    pub fn get(&self, account: &str) -> Result<Option<String>, Error> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(err) => Err(err.into()),
        }
    }

    /// Stores `secret` for `account`; an empty secret deletes the entry.
    ///
    /// # Errors
    ///
    /// The store is unavailable or refused the write.
    pub fn set(&self, account: &str, secret: &str) -> Result<(), Error> {
        if secret.is_empty() {
            return self.delete(account);
        }
        Ok(self.entry(account)?.set_password(secret)?)
    }

    /// Removes `account`'s secret; a missing one is not an error.
    ///
    /// # Errors
    ///
    /// The store is unavailable or refused the deletion.
    pub fn delete(&self, account: &str) -> Result<(), Error> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.into()),
        }
    }
}

#[cfg(windows)]
mod platform {
    pub const NAME: &str = "Windows Credential Manager";

    pub fn store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
        Ok(windows_native_keyring_store::Store::new()?)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    pub const NAME: &str = "the Secret Service";

    pub fn store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
        Ok(zbus_secret_service_keyring_store::Store::new()?)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    pub const NAME: &str = "none on this platform";

    pub fn store() -> keyring_core::Result<std::sync::Arc<keyring_core::CredentialStore>> {
        Err(keyring_core::Error::NoStorageAccess(
            "no credential store wired up for this platform".into(),
        ))
    }
}
