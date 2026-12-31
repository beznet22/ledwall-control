//! OS credential store access (ARCH §12): secrets (stream keys) live in
//! the platform store, referenced by name only. Windows uses the
//! Credential Manager via the `keyring` crate; other platforms report
//! `NotImplemented` until their parity slices (Keychain/Secret Service).
//! A memory store exists for tests/dev only — never for real keys.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::{Error, Result};

pub const SERVICE: &str = "ledwall-control";

/// Reference names are operator-chosen labels ("default", "youtube").
pub fn validate_reference(reference: &str) -> Result<()> {
    let ok = !reference.is_empty()
        && reference.len() <= 64
        && reference.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ' | '.'));
    if ok {
        Ok(())
    } else {
        Err(Error::Validation(format!("invalid credential reference '{reference}'")))
    }
}

pub trait CredentialStore: Send + Sync {
    fn set(&self, reference: &str, secret: &str) -> Result<()>;
    fn get(&self, reference: &str) -> Result<String>;
    fn delete(&self, reference: &str) -> Result<()>;
}

/// In-memory store for tests/dev. NOT for real secrets.
#[derive(Default)]
pub struct MemoryCredentialStore {
    map: Mutex<HashMap<String, String>>,
}

impl CredentialStore for MemoryCredentialStore {
    fn set(&self, reference: &str, secret: &str) -> Result<()> {
        validate_reference(reference)?;
        if secret.is_empty() {
            return Err(Error::Validation("empty secret refused".into()));
        }
        self.map.lock().unwrap().insert(reference.to_string(), secret.to_string());
        Ok(())
    }
    fn get(&self, reference: &str) -> Result<String> {
        validate_reference(reference)?;
        self.map
            .lock()
            .unwrap()
            .get(reference)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("credential '{reference}' not found")))
    }
    fn delete(&self, reference: &str) -> Result<()> {
        validate_reference(reference)?;
        self.map.lock().unwrap().remove(reference);
        Ok(())
    }
}

#[cfg(windows)]
pub struct OsCredentialStore;

#[cfg(windows)]
impl CredentialStore for OsCredentialStore {
    fn set(&self, reference: &str, secret: &str) -> Result<()> {
        validate_reference(reference)?;
        if secret.is_empty() {
            return Err(Error::Validation("empty secret refused".into()));
        }
        let entry = keyring::Entry::new(SERVICE, reference)
            .map_err(|e| Error::Protocol(format!("credential store open failed: {e}")))?;
        entry
            .set_password(secret)
            .map_err(|e| Error::Protocol(format!("credential store write failed for '{reference}': {e}")))
    }
    fn get(&self, reference: &str) -> Result<String> {
        validate_reference(reference)?;
        let entry = keyring::Entry::new(SERVICE, reference)
            .map_err(|e| Error::Protocol(format!("credential store open failed: {e}")))?;
        entry
            .get_password()
            .map_err(|_| Error::NotFound(format!("credential '{reference}' not found")))
    }
    fn delete(&self, reference: &str) -> Result<()> {
        validate_reference(reference)?;
        let entry = keyring::Entry::new(SERVICE, reference)
            .map_err(|e| Error::Protocol(format!("credential store open failed: {e}")))?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(_) => Err(Error::NotFound(format!("credential '{reference}' not found"))),
        }
    }
}

/// Production store for this platform. Non-Windows platforms land with
/// the OS-parity slices and honestly report NotImplemented until then.
pub fn os_credential_store() -> Box<dyn CredentialStore> {
    #[cfg(windows)]
    {
        Box::new(OsCredentialStore)
    }
    #[cfg(not(windows))]
    {
        struct Unavailable;
        impl CredentialStore for Unavailable {
            fn set(&self, _reference: &str, _secret: &str) -> Result<()> {
                Err(Error::NotImplemented("os credential store (platform parity pending)"))
            }
            fn get(&self, _reference: &str) -> Result<String> {
                Err(Error::NotImplemented("os credential store (platform parity pending)"))
            }
            fn delete(&self, _reference: &str) -> Result<()> {
                Err(Error::NotImplemented("os credential store (platform parity pending)"))
            }
        }
        Box::new(Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip_and_validation() {
        let s = MemoryCredentialStore::default();
        s.set("youtube", "sekret").unwrap();
        assert_eq!(s.get("youtube").unwrap(), "sekret");
        assert!(matches!(s.get("missing"), Err(Error::NotFound(_))));
        assert!(s.set("", "x").is_err());
        assert!(s.set("bad/ref", "x").is_err());
        assert!(s.set("ok", "").is_err());
        s.delete("youtube").unwrap();
        assert!(s.get("youtube").is_err());
    }
}
