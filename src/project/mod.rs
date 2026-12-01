mod config;
mod discovery;
mod error;

use std::path::PathBuf;

pub use config::{
    Language, ProgressSettings, ProjectConfig, ProjectSettings, ReadmeSettings, RunnerConfig,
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

    #[must_use]
    pub fn year_dir(&self, year: usize) -> PathBuf {
        self.solutions_dir()
            .join(format!("{}{year}", self.config.project.year_prefix))
    }
}
