use std::path::PathBuf;

#[derive(Debug)]
pub struct PlannedFile {
    pub path: PathBuf,
    pub content: String,
}

#[derive(Debug, Default)]
pub struct ScaffoldPlan {
    pub files: Vec<PlannedFile>,
}