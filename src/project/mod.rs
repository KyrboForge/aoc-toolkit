mod config;
mod error;
mod discovery;

use std::path::PathBuf;

pub use config::{
    Language,
    ProjectConfig,
    ProjectSettings,
    RunnerConfig,
};

pub use error::ProjectError;

#[derive(Debug)]
pub struct Project {
    pub root: PathBuf,
    pub config: ProjectConfig,
}

impl Project {
    #[must_use]
    pub fn solutions_dir(&self) -> PathBuf {
        self.root.join(&self.config.project.solutions)
    }

    #[must_use]
    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(&self.config.runner.manifest)
    }
}