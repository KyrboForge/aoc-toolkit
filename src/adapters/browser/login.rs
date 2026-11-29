use std::time::Duration;
use webbrowser::Browser;

use crate::client::error::ClientError;

const LOGIN_URL: &str = "https://adventofcode.com/auth/login";

const AOC_URL: &str = "https://adventofcode.com/";

const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const POLL_INTERVAL: Duration = Duration::from_secs(1);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct BrowserLogin;

impl BrowserLogin {
    pub(crate) fn execute() -> Result<String, ClientError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| {
                eprintln!("Browser configuration failed: {error}");

                ClientError::BrowserUnavailable
            })?;

        runtime.block_on(Self::login())
    }

    async fn login() -> Result<String, ClientError> {
        let profile = tempfile::tempdir().map_err(|_| ClientError::BrowserUnavailable)?;

        let mut builder = BrowserConfig::builder()
            .with_head()
            .respect_https_errors()
            .user_data_dir(profile.path())
            .launch_timeout(Duration::from_secs(30))
            .viewport(None);

        if let Some(executable) = std::env::var_os("AOC_BROWSER_PATH") {
            builder = builder.chrome_executable(executable);
        }

        let config = builder.build().map_err(|error| {
            eprintln!("Browser configuration failed: {error}");

            ClientError::BrowserUnavailable
        })?;

        let (mut browser, mut handler) = Browser::launch(config).await.map_err(|error| {
            eprintln!("Browser launch failed: {error}");

            ClientError::BrowserUnavailable
        })?;

        let handler_task = tokio::spawn(async move {
            while let Some(event) = handler.next().await {
                if event.is_err() {
                    break;
                }
            }
        });

        let result = tokio::select! {
            result = tokio::time::timeout(
                LOGIN_TIMEOUT,
                Self::authenticate(&browser),
            ) => {
                result.map_err(|_| ClientError::LoginTimeout)
                    .and_then(|result| result)
            }

            _ = tokio::signal::ctrl_c() => {
                Err(ClientError::LoginCancelled)
            }
        };

        let closed = matches!(
            tokio::time::timeout(CLOSE_TIMEOUT, browser.close(),).await,
            Ok(Ok(_))
        );

        let exited = closed
            && matches!(
                tokio::time::timeout(CLOSE_TIMEOUT, browser.wait(),).await,
                Ok(Ok(_))
            );

        if !exited {
            let _ = browser.kill().await;
        }

        handler_task.abort();
        let _ = handler_task.await;

        drop(browser);

        profile.close().map_err(|_| ClientError::BrowserCleanup)?;

        result
    }

    async fn authenticate(browser: &Browser) -> Result<String, ClientError> {
        let page = browser
            .new_page(LOGIN_URL)
            .await
            .map_err(|_| ClientError::BrowserLoginFailed)?;

        Self::wait_for_session(&page).await
    }

    async fn wait_for_session(page: &Page) -> Result<String, ClientError> {
        loop {
            let url = page
                .url()
                .await
                .map_err(|_| ClientError::BrowserLoginFailed)?;

            if url.as_deref().is_some_and(Self::is_aoc_url) {
                let response = page
                    .execute(GetCookiesParams::builder().url(AOC_URL).build())
                    .await
                    .map_err(|error| {
                        eprintln!("Browser configuration failed: {error}");

                        ClientError::BrowserUnavailable
                    })?;

                let session = response.result.cookies.into_iter().find(|cookie| {
                    cookie.name == "session"
                        && cookie.domain.trim_start_matches('.') == "adventofcode.com"
                        && cookie.path == "/"
                        && !cookie.value.is_empty()
                });

                if let Some(session) = session {
                    return Ok(session.value);
                }
            }

            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }

    fn is_aoc_url(url: &str) -> bool {
        url.starts_with(AOC_URL)
    }
}
