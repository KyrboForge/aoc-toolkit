use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use super::error::ScaffoldError;

#[derive(Debug)]
pub struct PlannedFile {
    pub path: PathBuf,
    pub content: String,
}

#[derive(Debug, Default)]
pub struct ScaffoldPlan {
    files: Vec<PlannedFile>,
}

impl ScaffoldPlan {
    pub fn add_file(
        &mut self,
        path: impl Into<PathBuf>,
        content: impl Into<String>,
    ) -> Result<(), ScaffoldError> {
        let path = path.into();

        if path.as_os_str().is_empty()
            || !path.components().all(|component| {
            matches!(component, Component::Normal(_))
        })
        {
            return Err(ScaffoldError::InvalidPath(path));
        }

        if self.files.iter().any(|file| {
            file.path.starts_with(&path)
                || path.starts_with(&file.path)
        }) {
            return Err(ScaffoldError::PathConflict(path));
        }

        self.files.push(PlannedFile {
            path,
            content: content.into(),
        });

        Ok(())
    }

    #[must_use]
    pub fn files(&self) -> &[PlannedFile] {
        &self.files
    }

    pub fn validate(
        &self,
        root: &Path,
    ) -> Result<(), ScaffoldError> {
        for file in &self.files {
            let destination = root.join(&file.path);

            match destination.symlink_metadata() {
                Ok(_) => {
                    return Err(
                        ScaffoldError::FileExists(destination)
                    );
                }
                Err(error)
                if error.kind() == std::io::ErrorKind::NotFound =>
                    {
                        // File does not exist.
                    }
                Err(source) => {
                    return Err(ScaffoldError::Io {
                        path: destination,
                        source,
                    });
                }
            }

            let mut current = root.to_path_buf();

            if let Some(parent) = file.path.parent() {
                for component in parent.components() {
                    current.push(component.as_os_str());

                    match current.symlink_metadata() {
                        Ok(metadata) => {
                            if metadata.file_type().is_symlink() {
                                return Err(
                                    ScaffoldError::SymbolicLink(current)
                                );
                            }

                            if !metadata.is_dir() {
                                return Err(
                                    ScaffoldError::NotDirectory(current)
                                );
                            }
                        }
                        Err(error)
                        if error.kind()
                            == std::io::ErrorKind::NotFound =>
                            {}
                        Err(source) => {
                            return Err(ScaffoldError::Io {
                                path: current,
                                source,
                            });
                        }
                    }
                }
            }
        }

        Ok(())
    }

    pub fn apply(
        &self,
        root: &Path,
    ) -> Result<Vec<PathBuf>, ScaffoldError> {
        self.validate(root)?;

        let mut created = Vec::new();

        for file in &self.files {
            let destination = root.join(&file.path);

            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|source| {
                    ScaffoldError::Io {
                        path: parent.to_path_buf(),
                        source,
                    }
                })?;
            }

            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&destination)
                .map_err(|source| ScaffoldError::Io {
                    path: destination.clone(),
                    source,
                })?;

            output
                .write_all(file.content.as_bytes())
                .map_err(|source| ScaffoldError::Io {
                    path: destination.clone(),
                    source,
                })?;

            created.push(destination);
        }

        Ok(created)
    }
}


#[cfg(test)]
mod tests {
    use super::ScaffoldPlan;
    use crate::scaffold::error::ScaffoldError;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn creates_file_with_expected_content() {
        let directory = tempdir().unwrap();
        let mut plan = ScaffoldPlan::default();

        plan.add_file("hello.txt", "Hello world").unwrap();

        let created = plan.apply(directory.path()).unwrap();

        let expected = directory.path().join("hello.txt");

        assert_eq!(created, vec![expected.clone()]);
        assert_eq!(
            fs::read_to_string(expected).unwrap(),
            "Hello world"
        );
    }

    #[test]
    fn creates_nested_directories() {
        let directory = tempdir().unwrap();
        let mut plan = ScaffoldPlan::default();

        plan.add_file(
            "src/common/mod.rs",
            "// Common utilities",
        )
            .unwrap();

        plan.apply(directory.path()).unwrap();

        assert!(
            directory.path().join("src/common/mod.rs").is_file()
        );
    }

    #[test]
    fn rejects_existing_file_without_overwriting_it() {
        let directory = tempdir().unwrap();
        let destination = directory.path().join("existing.txt");

        fs::write(&destination, "original").unwrap();

        let mut plan = ScaffoldPlan::default();

        plan.add_file("existing.txt", "replacement").unwrap();

        let result = plan.apply(directory.path());

        assert!(matches!(
            result,
            Err(ScaffoldError::FileExists(_))
        ));

        assert_eq!(
            fs::read_to_string(destination).unwrap(),
            "original"
        );
    }

    #[test]
    fn rejects_duplicate_paths() {
        let mut plan = ScaffoldPlan::default();

        plan.add_file("hello.txt", "first").unwrap();

        let result = plan.add_file("hello.txt", "second");

        assert!(matches!(
            result,
            Err(ScaffoldError::PathConflict(_))
        ));

        assert_eq!(plan.files().len(), 1);
    }

    #[test]
    fn rejects_file_directory_conflicts() {
        let mut plan = ScaffoldPlan::default();

        plan.add_file("src", "not a directory").unwrap();

        let result = plan.add_file("src/main.rs", "content");

        assert!(matches!(
            result,
            Err(ScaffoldError::PathConflict(_))
        ));
    }

    #[test]
    fn rejects_reverse_file_directory_conflicts() {
        let mut plan = ScaffoldPlan::default();

        plan.add_file("src/main.rs", "content").unwrap();

        let result = plan.add_file("src", "not a directory");

        assert!(matches!(
            result,
            Err(ScaffoldError::PathConflict(_))
        ));
    }

    #[test]
    fn rejects_absolute_paths() {
        let directory = tempdir().unwrap();
        let absolute_path = directory.path().join("hello.txt");

        let mut plan = ScaffoldPlan::default();

        let result = plan.add_file(absolute_path, "content");

        assert!(matches!(
            result,
            Err(ScaffoldError::InvalidPath(_))
        ));
    }

    #[test]
    fn rejects_parent_directory_traversal() {
        let mut plan = ScaffoldPlan::default();

        let result = plan.add_file(
            "../outside.txt",
            "content",
        );

        assert!(matches!(
            result,
            Err(ScaffoldError::InvalidPath(_))
        ));
    }

    #[test]
    fn rejects_empty_paths() {
        let mut plan = ScaffoldPlan::default();

        let result = plan.add_file("", "content");

        assert!(matches!(
            result,
            Err(ScaffoldError::InvalidPath(_))
        ));
    }

    #[test]
    fn validation_does_not_create_files() {
        let directory = tempdir().unwrap();
        let mut plan = ScaffoldPlan::default();

        plan.add_file("src/main.rs", "content").unwrap();

        plan.validate(directory.path()).unwrap();

        assert!(!directory.path().join("src").exists());
    }

    #[test]
    fn creates_no_files_when_preflight_fails() {
        let directory = tempdir().unwrap();

        fs::write(
            directory.path().join("existing.txt"),
            "original",
        )
            .unwrap();

        let mut plan = ScaffoldPlan::default();

        plan.add_file("new.txt", "new").unwrap();
        plan.add_file("existing.txt", "replacement").unwrap();

        assert!(plan.apply(directory.path()).is_err());

        assert!(!directory.path().join("new.txt").exists());

        assert_eq!(
            fs::read_to_string(
                directory.path().join("existing.txt")
            )
                .unwrap(),
            "original"
        );
    }

    #[test]
    fn rejects_existing_file_as_parent_directory() {
        let directory = tempdir().unwrap();

        fs::write(directory.path().join("src"), "content")
            .unwrap();

        let mut plan = ScaffoldPlan::default();

        plan.add_file("src/main.rs", "content").unwrap();

        assert!(plan.apply(directory.path()).is_err());

        assert_eq!(
            fs::read_to_string(directory.path().join("src"))
                .unwrap(),
            "content"
        );
    }
}