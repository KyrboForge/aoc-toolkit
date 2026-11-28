use std::path::PathBuf;

use crate::project::Language;

#[derive(Debug)]
pub struct InitOptions {
    pub destination: PathBuf,
    pub package_name: String,
    pub language: Language,
}

#[derive(Debug)]
pub struct InitReport {
    pub root: PathBuf,
    pub package_name: String,
    pub created_files: Vec<PathBuf>,
}
