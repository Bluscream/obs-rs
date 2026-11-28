//! A plugin's own settings as a JSON file, typically in its OBS config
//! directory ([`ModuleRef::config_path`](crate::module::ModuleRef::config_path)).
//!
//! Plain JSON on purpose: anything secret belongs in the operating
//! system's credential store ([`crate::secret`], feature `secrets`).
//! Writes go through a temporary file and a rename, so a crash never leaves
//! a half-written file; on Unix the file is readable by its owner only.
//!
//! ```no_run
//! # use obs_rs::module::ModuleRef;
//! #[derive(Default, serde::Serialize, serde::Deserialize)]
//! #[serde(default)]
//! struct Settings { server_url: String }
//!
//! # fn demo(module: &ModuleRef) -> std::io::Result<()> {
//! let path = module.config_path("settings.json").map_err(std::io::Error::other)?;
//! let mut settings: Settings = obs_rs::settings::load(&path)?;
//! settings.server_url = "http://example.com".into();
//! obs_rs::settings::save(&path, &settings)?;
//! # Ok(())
//! # }
//! ```

use std::io;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Reads `path`; a missing file gives `T::default()`.
///
/// # Errors
///
/// I/O errors other than "not found", and JSON that does not match `T`.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(err) => Err(err),
    }
}

/// Writes `value` to `path` as pretty-printed JSON, creating the directory.
///
/// # Errors
///
/// Serialization and I/O errors.
pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    write_private(&tmp, &json)?;
    std::fs::rename(&tmp, path)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)
}

/// On Windows the per-user profile directory already restricts access.
#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
    #[serde(default)]
    struct Sample {
        name: String,
        count: u32,
    }

    #[test]
    fn round_trips_and_defaults_when_missing() {
        let dir = std::env::temp_dir().join(format!("obs-rs-settings-{}", std::process::id()));
        let path = dir.join("nested").join("settings.json");
        assert_eq!(load::<Sample>(&path).unwrap(), Sample::default());
        let value = Sample {
            name: "x".into(),
            count: 3,
        };
        save(&path, &value).unwrap();
        assert_eq!(load::<Sample>(&path).unwrap(), value);
        assert!(!dir.join("nested").join("settings.json.tmp").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn invalid_json_is_an_error_not_a_default() {
        let dir = std::env::temp_dir().join(format!("obs-rs-settings-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert!(load::<Sample>(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
