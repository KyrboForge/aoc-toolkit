use super::error::ClientError;
use super::http::AocHttpClient;
use super::request::unix_timestamp;
use super::{cache, session};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

mod negative;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputSource {
    Cached,
    Downloaded,
}

pub struct InputStore {
    root: PathBuf,
    #[cfg(feature = "cli")]
    account_id: u64,
    download_lock: PathBuf,
    token: String,
    http: Option<AocHttpClient>,
}

impl InputStore {
    fn new(root: &Path, account_id: u64, token: String) -> Self {
        Self {
            root: root.join("inputs").join(account_id.to_string()),
            #[cfg(feature = "cli")]
            account_id,
            download_lock: root.join("download.lock"),
            token,
            http: None,
        }
    }

    /// Creates an account-specific global input store.
    ///
    /// # Errors
    ///
    /// Returns an error if the cache directory, session
    /// or account identity cannot be resolved.
    pub fn global() -> Result<Self, ClientError> {
        Self::open(|root, token| {
            let http = AocHttpClient::new()?;
            let account_id = http.verify_session_at(root, token)?;
            session::SessionStore::remember_account_at(root, token, account_id)?;
            Ok((account_id, http))
        })
    }

    #[cfg(feature = "cli")]
    pub(crate) fn for_submission_run() -> Result<Self, ClientError> {
        Self::open(|_, _| Err(ClientError::SubmissionAccountUnknown))
    }

    #[cfg(feature = "cli")]
    pub(crate) fn for_bulk() -> Result<Self, ClientError> {
        Self::open(|_, _| Err(ClientError::BulkAccountUnknown))
    }

    fn open(
        identify: impl FnOnce(&Path, &str) -> Result<(u64, AocHttpClient), ClientError>,
    ) -> Result<Self, ClientError> {
        let root = cache::root()?;
        let token = session::get_session()?;
        if let Some(account_id) = session::SessionStore::known_account(&root, &token)? {
            return Ok(Self::new(&root, account_id, token));
        }
        let (account_id, http) = identify(&root, &token)?;
        let mut store = Self::new(&root, account_id, token);
        store.http = Some(http);
        Ok(store)
    }

    #[cfg(feature = "cli")]
    pub(crate) fn account_root(&self) -> &Path {
        &self.root
    }

    #[cfg(feature = "cli")]
    pub(crate) fn account_id(&self) -> u64 {
        self.account_id
    }

    /// Returns cached puzzle input or downloads it from Advent of Code.
    ///
    /// # Errors
    ///
    /// Returns an error if the input cannot be read,
    /// downloaded, or stored in the cache.
    pub fn get(&mut self, year: usize, day: usize) -> Result<String, ClientError> {
        self.get_with_source(year, day).map(|(input, _)| input)
    }

    /// Returns puzzle input together with its acquisition source.
    ///
    /// # Errors
    ///
    /// Returns an error if the input cannot be read,
    /// downloaded, or stored in the cache.
    pub fn get_with_source(
        &mut self,
        year: usize,
        day: usize,
    ) -> Result<(String, InputSource), ClientError> {
        self.acquire(year, day, false)
    }

    /// Downloads a fresh puzzle input even when a cached copy exists.
    /// Bypasses negative cache entries while honoring the shared request policy.
    /// The previous copy is preserved if downloading or storing fails.
    /// # Errors
    /// Returns an error if the input cannot be downloaded or stored.
    pub fn refresh(
        &mut self,
        year: usize,
        day: usize,
    ) -> Result<(String, InputSource), ClientError> {
        self.acquire(year, day, true)
    }

    fn acquire(
        &mut self,
        year: usize,
        day: usize,
        force: bool,
    ) -> Result<(String, InputSource), ClientError> {
        self.acquire_with_clock(year, day, force, unix_timestamp)
    }

    fn acquire_with_clock(
        &mut self,
        year: usize,
        day: usize,
        force: bool,
        clock: impl FnOnce() -> Result<u64, ClientError>,
    ) -> Result<(String, InputSource), ClientError> {
        let path = self.input_path(year, day);

        if !force && let Some(cached) = Self::read_cached(&path)? {
            return Ok((cached, InputSource::Cached));
        }

        let _guard = cache::lock(&self.download_lock)?;

        // Another process may have downloaded the input
        // while we were waiting for the lock.
        if !force && let Some(cached) = Self::read_cached(&path)? {
            return Ok((cached, InputSource::Cached));
        }

        let negative_path = path.with_extension("unavailable");
        let now = clock()?;
        if !force
            && let Some(retry_after_seconds) = negative::retry_after(&negative_path, now, year, day)
        {
            return Err(ClientError::InputNegativeCached {
                retry_after_seconds,
            });
        }

        let input = match self.download(year, day) {
            Err(error @ ClientError::InputNotUnlocked) => {
                // Preserve the HTTP result if this optional timestamp write fails.
                let _ = cache::store(&negative_path, &now.to_string());
                return Err(error);
            }
            result => result?,
        };

        cache::store(&path, &input)?;
        let _ = fs::remove_file(negative_path);

        Ok((input, InputSource::Downloaded))
    }

    /// Returns the platform-specific global input cache directory.
    ///
    /// # Errors
    ///
    /// Returns an error if the system cache directory
    /// cannot be determined.
    pub fn global_cache_root() -> Result<PathBuf, ClientError> {
        Ok(cache::root()?.join("inputs"))
    }

    fn input_path(&self, year: usize, day: usize) -> PathBuf {
        input_path(&self.root, year, day)
    }

    #[cfg(feature = "cli")]
    pub(crate) fn require_cached(&self, year: usize, day: usize) -> Result<(), ClientError> {
        // A read error would name the private cache path.
        Self::read_cached(&self.input_path(year, day))
            .ok()
            .flatten()
            .map(|_| ())
            .ok_or(ClientError::InputUnavailable)
    }

    fn read_cached(path: &Path) -> Result<Option<String>, ClientError> {
        match fs::read_to_string(path) {
            Ok(input) if input.trim().is_empty() => Ok(None),

            Ok(input) => Ok(Some(input)),

            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),

            Err(source) => Err(cache::io_error(path, source)),
        }
    }

    fn download(&mut self, year: usize, day: usize) -> Result<String, ClientError> {
        let http = match &self.http {
            Some(http) => http,
            None => self.http.insert(AocHttpClient::new()?),
        };

        http.fetch_input(year, day, &self.token)
    }
}

fn input_path(account_root: &Path, year: usize, day: usize) -> PathBuf {
    account_root
        .join(year.to_string())
        .join(format!("{day}.txt"))
}

/// Whether a non-blank input is cached. Never contacts the service.
#[cfg(feature = "cli")]
pub(crate) fn has_input(account_root: &Path, year: usize, day: usize) -> Result<bool, ClientError> {
    InputStore::read_cached(&input_path(account_root, year, day)).map(|input| input.is_some())
}

/// The input directory and ID of an already verified account, without any request.
#[cfg(feature = "cli")]
pub(crate) fn known_account() -> Result<Option<(PathBuf, u64)>, ClientError> {
    let Some((token, _)) = session::resolve_session()? else {
        return Ok(None);
    };
    let root = cache::root()?;
    Ok(session::SessionStore::known_account(&root, &token)?
        .map(|id| (root.join("inputs").join(id.to_string()), id)))
}

#[cfg(feature = "tui")]
pub(crate) fn is_cached(account_root: &Path, year: usize, day: usize) -> std::io::Result<bool> {
    match fs::metadata(input_path(account_root, year, day)) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.len() > 0),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
pub(crate) mod test_server;
#[cfg(test)]
mod tests;
