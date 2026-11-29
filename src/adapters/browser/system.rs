use crate::client::error::ClientError;

const LOGIN_URL: &str = "https://adventofcode.com/auth/login";

pub(crate) struct SystemBrowser;

impl SystemBrowser {
    pub(crate) fn open(url: &str) -> Result<(), ClientError> {
        webbrowser::open(url).map_err(|_| ClientError::BrowserUnavailable)
    }

    pub(crate) fn open_login() -> Result<(), ClientError> {
        Self::open(LOGIN_URL)
    }
}
