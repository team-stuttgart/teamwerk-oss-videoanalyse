//! Vault keeps the TeamWERK refresh token in the operating system's keychain (change
//! remember-login): the macOS keychain or the Windows Credential Manager. Never the password,
//! never a file. Elsewhere there is no vault: the login then works as without "stay signed in".

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Service name of the keychain entries.
pub const SERVICE: &str = "TeamWERK-VideoAnalyse";

/// Service name before the app was renamed (change videoanalyse-name): an entry found there is
/// moved to SERVICE on first read.
pub const OLD_SERVICE: &str = "SpielWERK TeamWERK";

/// Why the vault could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultError {
    /// no keychain on this system
    Unavailable,
    /// the keychain refused or failed (access denied, locked, platform error)
    Failed(String),
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VaultError::Unavailable => f.write_str("kein Schlüsselbund auf diesem System"),
            VaultError::Failed(m) => write!(f, "Schlüsselbund: {m}"),
        }
    }
}

pub type VaultResult<T> = std::result::Result<T, VaultError>;

/// A store of one secret per account.
pub trait Vault: Send + Sync {
    /// The secret of the account, None without an entry.
    fn get(&self, account: &str) -> VaultResult<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> VaultResult<()>;
    /// Deletes the entry; no entry is no error.
    fn delete(&self, account: &str) -> VaultResult<()>;
}

/// The account of an entry: the normalised server address and the e-mail in lower case.
pub fn account(server: &str, email: &str) -> String {
    format!("{} {}", server.trim().trim_end_matches('/'), email.trim().to_lowercase())
}

/// The vault of this system: the keychain on macOS and Windows; HB_VAULT=off turns it off
/// (scripts and checks that must not touch the keychain).
pub fn os() -> Arc<dyn Vault> {
    if std::env::var("HB_VAULT").is_ok_and(|v| v == "off") {
        return Arc::new(NoVault);
    }
    #[cfg(any(target_os = "macos", windows))]
    {
        Arc::new(OsVault)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Arc::new(NoVault)
    }
}

/// No keychain: every call reports Unavailable.
pub struct NoVault;

impl Vault for NoVault {
    fn get(&self, _: &str) -> VaultResult<Option<String>> {
        Err(VaultError::Unavailable)
    }
    fn set(&self, _: &str, _: &str) -> VaultResult<()> {
        Err(VaultError::Unavailable)
    }
    fn delete(&self, _: &str) -> VaultResult<()> {
        Err(VaultError::Unavailable)
    }
}

/// In memory (tests; several clients share one to stand for several processes).
#[derive(Default)]
pub struct MemVault(pub Mutex<HashMap<String, String>>);

impl Vault for MemVault {
    fn get(&self, account: &str) -> VaultResult<Option<String>> {
        Ok(self.0.lock().unwrap().get(account).cloned())
    }
    fn set(&self, account: &str, secret: &str) -> VaultResult<()> {
        self.0.lock().unwrap().insert(account.to_string(), secret.to_string());
        Ok(())
    }
    fn delete(&self, account: &str) -> VaultResult<()> {
        self.0.lock().unwrap().remove(account);
        Ok(())
    }
}

/// The keychain of macOS or Windows.
#[cfg(any(target_os = "macos", windows))]
pub struct OsVault;

#[cfg(any(target_os = "macos", windows))]
impl OsVault {
    fn entry(account: &str) -> VaultResult<keyring::Entry> {
        keyring::Entry::new(SERVICE, account).map_err(os_err)
    }

    /// The token under the old service name, moved to the new one (and deleted there).
    fn take_old(account: &str) -> VaultResult<Option<String>> {
        let old = keyring::Entry::new(OLD_SERVICE, account).map_err(os_err)?;
        match old.get_password() {
            Ok(s) => {
                Self::entry(account)?.set_password(&s).map_err(os_err)?;
                let _ = old.delete_credential();
                Ok(Some(s))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(os_err(e)),
        }
    }
}

#[cfg(any(target_os = "macos", windows))]
fn os_err(e: keyring::Error) -> VaultError {
    match e {
        keyring::Error::NoStorageAccess(_) => VaultError::Failed("kein Zugriff".into()),
        other => VaultError::Failed(other.to_string()),
    }
}

#[cfg(any(target_os = "macos", windows))]
impl Vault for OsVault {
    fn get(&self, account: &str) -> VaultResult<Option<String>> {
        match Self::entry(account)?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Self::take_old(account),
            Err(e) => Err(os_err(e)),
        }
    }
    fn set(&self, account: &str, secret: &str) -> VaultResult<()> {
        Self::entry(account)?.set_password(secret).map_err(os_err)
    }
    fn delete(&self, account: &str) -> VaultResult<()> {
        if let Ok(old) = keyring::Entry::new(OLD_SERVICE, account) {
            let _ = old.delete_credential();
        }
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(os_err(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_normalises() {
        assert_eq!(
            account(" https://tw.example.org/ ", " Trainer@Example.org "),
            "https://tw.example.org trainer@example.org"
        );
    }

    /// The real keychain (run by hand: cargo test -p hb_teamwerk -- --ignored): an entry under
    /// the old service name moves to the new one. The test binary writes the old entry itself,
    /// so macOS asks nothing.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    #[ignore]
    fn os_vault_moves_old_entry() {
        let acc = format!("test-{} umzug@example.org", std::process::id());
        keyring::Entry::new(OLD_SERVICE, &acc).unwrap().set_password("alt-token").unwrap();
        assert_eq!(OsVault.get(&acc), Ok(Some("alt-token".into())));
        let old = keyring::Entry::new(OLD_SERVICE, &acc).unwrap().get_password();
        assert!(matches!(old, Err(keyring::Error::NoEntry)), "old entry left: {old:?}");
        assert_eq!(keyring::Entry::new(SERVICE, &acc).unwrap().get_password().unwrap(), "alt-token");
        OsVault.delete(&acc).unwrap();
        assert_eq!(OsVault.get(&acc), Ok(None));
    }

    #[test]
    fn mem_vault() {
        let v = MemVault::default();
        assert_eq!(v.get("a"), Ok(None));
        v.set("a", "x").unwrap();
        assert_eq!(v.get("a"), Ok(Some("x".into())));
        v.delete("a").unwrap();
        v.delete("a").unwrap();
        assert_eq!(v.get("a"), Ok(None));
        assert_eq!(NoVault.get("a"), Err(VaultError::Unavailable));
    }
}
