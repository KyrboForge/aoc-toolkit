use keyring::v1::{Entry, Error};

use super::error::ClientError;
use super::http::session_cookie;
#[cfg(feature = "cli")]
use sha2::{Digest, Sha256};

#[cfg(feature = "cli")]
use super::cache;

const SERVICE: &str = "dev.kyrboforge.aoc-toolkit";
const ACCOUNT: &str = "adventofcode.com";

pub(crate) struct SessionStore;

impl SessionStore {
    fn entry() -> Result<Entry, ClientError> {
        Entry::new(SERVICE, ACCOUNT).map_err(|_| ClientError::CredentialStore)
    }

    pub(crate) fn load() -> Result<Option<String>, ClientError> {
        match Self::entry()?.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(ClientError::CredentialStore),
        }
    }

    #[cfg(feature = "cli")]
    pub(crate) fn save(token: &str) -> Result<(), ClientError> {
        session_cookie(token)?;

        Self::entry()?
            .set_password(token)
            .map_err(|_| ClientError::CredentialStore)
    }

    #[cfg(feature = "cli")]
    pub(crate) fn delete() -> Result<(), ClientError> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(ClientError::CredentialStore),
        }
    }

    #[cfg(feature = "cli")]
    pub(crate) fn remember_account(token: &str, account_id: u64) -> Result<(), ClientError> {
        let fingerprint = format!("{:x}", Sha256::digest(token.as_bytes()));

        let path = cache::root()?
            .join("sessions")
            .join(format!("{fingerprint}.txt"));

        cache::store(&path, &account_id.to_string())
    }
}

pub(super) fn get_session() -> Result<String, ClientError> {
    if let Ok(token) = dotenvy::var("SESSION_ID") {
        session_cookie(&token)?;

        return Ok(token);
    }

    let token = SessionStore::load()?.ok_or(ClientError::MissingSession)?;

    session_cookie(&token)?;

    Ok(token)
}
