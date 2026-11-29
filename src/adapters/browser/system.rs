use crate::client::error::ClientError;

const LOGIN_URL: &str = "https://adventofcode.com/auth/login";

pub(crate) struct SystemBrowser;

impl SystemBrowser {
    pub(crate) fn open_login() -> Result<(), ClientError> {
        webbrowser::open(LOGIN_URL).map_err(|_| ClientError::BrowserUnavailable)
    }
}
