use super::error::ClientError;
use super::http::AocHttpClient;
use super::{cache, session};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub struct InputStore {
    root: PathBuf,
    http: Option<AocHttpClient>,
}

impl InputStore {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            http: None,
        }
    }

    /// Returns cached puzzle input or downloads it from Advent of Code.
    ///
    /// # Errors
    ///
    /// Returns an error if the input cannot be read,
    /// downloaded, or stored in the local cache.
    pub fn get(&mut self, year: usize, day: usize) -> Result<String, ClientError> {
        let path = self.input_path(year, day);

        if let Some(cached) = Self::read_cached(&path)? {
            return Ok(cached);
        }

        let input = self.download(year, day)?;

        cache::store(&path, &input)?;

        Ok(input)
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
        self.root.join(year.to_string()).join(format!("{day}.txt"))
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
        let token = session::get_session()?;

        let http = match &self.http {
            Some(http) => http,
            None => self.http.insert(AocHttpClient::new()?),
        };

        http.fetch_input(year, day, &token)
    }
}

#[cfg(test)]
mod tests;
