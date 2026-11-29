use crate::client::session::SessionStore;

pub use crate::client::error::ClientError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthStatus {
    Configured,
    Missing,
}

/// Stores the session in the system credential store.
///
/// # Errors
///
/// Returns an error if the token format is invalid
/// or the credential store cannot be accessed.
pub fn login(token: &str) -> Result<(), ClientError> {
    SessionStore::save(token)
}

/// Checks whether a stored session exists.
///
/// # Errors
///
/// Returns an error if the credential store cannot be accessed.
pub fn status() -> Result<AuthStatus, ClientError> {
    match SessionStore::load()? {
        Some(_) => Ok(AuthStatus::Configured),
        None => Ok(AuthStatus::Missing),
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
