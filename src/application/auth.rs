use crate::client::cache;
use crate::client::http::AocHttpClient;
use crate::client::session::SessionStore;
use crate::client::session::resolve_session;

pub use crate::client::error::ClientError;

pub use crate::client::session::SessionSource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthStatus {
    Authenticated(SessionSource),
    Expired(SessionSource),
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalAuthStatus {
    Recognized(SessionSource),
    Unverified(SessionSource),
    Missing,
}

/// Returns locally known session information without network access.
///
/// A recognized session has a cached account binding, but may
/// no longer be valid on the Advent of Code server.
///
/// # Errors
///
/// Returns an error if session configuration, credential access,
/// or the local account binding cannot be read.
pub fn local_status() -> Result<LocalAuthStatus, ClientError> {
    let Some((token, source)) = resolve_session()? else {
        return Ok(LocalAuthStatus::Missing);
    };

    let root = cache::root()?;

    if SessionStore::known_account(&root, &token)?.is_some() {
        Ok(LocalAuthStatus::Recognized(source))
    } else {
        Ok(LocalAuthStatus::Unverified(source))
    }
}

/// Verifies and securely stores an Advent of Code session.
///
/// # Errors
///
/// Returns an error if the session cannot be verified
/// or stored in the credential store.
pub fn login(token: &str) -> Result<(), ClientError> {
    let account_id = AocHttpClient::new()?.verify_session(token)?;

    SessionStore::remember_account(token, account_id)?;

    SessionStore::save(token)
}

/// Verifies the effective Advent of Code session.
///
/// # Errors
///
/// Returns an error if session configuration,
/// identity verification or credential access fails.
pub fn status() -> Result<AuthStatus, ClientError> {
    let Some((token, source)) = resolve_session()? else {
        return Ok(AuthStatus::Missing);
    };

    match AocHttpClient::new()?.verify_session(&token) {
        Ok(account_id) => {
            SessionStore::remember_account(&token, account_id)?;

            Ok(AuthStatus::Authenticated(source))
        }

        Err(ClientError::Unauthorized) => Ok(AuthStatus::Expired(source)),

        Err(error) => Err(error),
    }
}

/// Removes the stored session.
///
/// # Errors
///
/// Returns an error if the credential cannot be removed.
pub fn logout() -> Result<(), ClientError> {
    SessionStore::delete()
}
