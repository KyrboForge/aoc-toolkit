use super::error::ClientError;

pub(super) fn get_session() -> Result<String, ClientError> {
    dotenvy::var("SESSION_ID").map_err(|_| ClientError::MissingSession)
}
