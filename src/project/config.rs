use serde::Deserialize;
use std::path::PathBuf;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct ProjectConfig {
    pub schema_version: u32,
    pub project: ProjectSettings,
    pub runner: RunnerConfig,

    #[serde(default)]
    pub progress: ProgressSettings,
}

#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
pub struct ProgressSettings {
    #[serde(default)]
    pub readme: ReadmeSettings,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct ReadmeSettings {
    #[serde(default)]
    pub enabled: bool,
    pub path: Option<PathBuf>,
    #[serde(default)]
    pub update_on_run: bool,
    #[serde(default = "default_update_on_sync")]
    pub update_on_sync: bool,
}

const fn default_update_on_sync() -> bool {
    true
}

impl Default for ReadmeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            path: None,
            update_on_run: false,
            update_on_sync: default_update_on_sync(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProgressSettings, ReadmeSettings};

    #[test]
    fn readme_sync_defaults_to_enabled_but_requires_readme_opt_in() {
        let defaults = ReadmeSettings::default();
        assert!(!defaults.enabled);
        assert!(defaults.update_on_sync);

        let settings: ProgressSettings = toml::from_str("[readme]\nenabled = true").unwrap();
        assert!(settings.readme.enabled);
        assert!(settings.readme.update_on_sync);

        let settings: ProgressSettings =
            toml::from_str("[readme]\nenabled = true\nupdate_on_sync = false").unwrap();
        assert!(!settings.readme.update_on_sync);
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct ProjectSettings {
    pub language: Language,
    pub solutions: PathBuf,

    #[serde(default = "default_year_prefix")]
    pub year_prefix: String,
}

fn default_year_prefix() -> String {
    String::new()
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
pub struct RunnerConfig {
    pub manifest: PathBuf,
    pub binary: Option<String>,
    pub profile: String,
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Rust,
}
