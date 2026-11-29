use serde::Serialize;

#[derive(Debug, Serialize)]
struct ProjectTemplateContext<'a> {
    package_name: &'a str,
    crate_name: &'a str,
    toolkit_version: &'static str,
    toolkit_git_rev: Option<&'a str>,
    language: &'static str,
    solutions_dir: &'static str,
    year_prefix: &'a str,
    manifest: &'static str,
    profile: &'static str,
    binary: Option<&'a str>,
}

const PROJECT_TEMPLATES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        include_str!("../../../templates/rust/project/Cargo.toml.j2"),
    ),
    (
        ".gitignore",
        include_str!("../../../templates/rust/project/.gitignore.j2"),
    ),
    (
        "src/lib.rs",
        include_str!("../../../templates/rust/project/lib.rs.j2"),
    ),
    (
        "src/main.rs",
        include_str!("../../../templates/rust/project/main.rs.j2"),
    ),
    (
        "src/common/mod.rs",
        include_str!("../../../templates/rust/project/common.rs.j2"),
    ),
    (
        "aoc.toml",
        include_str!("../../../templates/shared/aoc.toml.j2"),
    ),
    (
        "README.md",
        include_str!("../../../templates/shared/README.md.j2"),
    ),
    (
        "AGENTS.md",
        include_str!("../../../templates/shared/AGENTS.md.j2"),
    ),
    (
        "CLAUDE.md",
        include_str!("../../../templates/shared/CLAUDE.md.j2"),
    ),
];

use crate::application::init::InitOptions;
use crate::scaffold::error::ScaffoldError;
use crate::scaffold::filesystem::ScaffoldPlan;
use crate::scaffold::template::TemplateEngine;

/// Builds a scaffold plan for a new Rust project.
///
/// The package name must be validated by the application layer.
///
/// # Errors
///
/// Returns an error if a template cannot be registered,
/// rendered or added to the scaffold plan.
pub(crate) fn build_init_plan(options: &InitOptions) -> Result<ScaffoldPlan, ScaffoldError> {
    let crate_name = options.package_name.replace('-', "_");

    let context = ProjectTemplateContext {
        package_name: &options.package_name,
        crate_name: &crate_name,
        toolkit_version: env!("CARGO_PKG_VERSION"),
        toolkit_git_rev: None,
        language: "rust",
        solutions_dir: "src",
        year_prefix: "",
        manifest: "Cargo.toml",
        profile: "release",
        binary: None,
    };

    let mut engine = TemplateEngine::new();
    let mut plan = ScaffoldPlan::default();

    for &(path, source) in PROJECT_TEMPLATES {
        engine.register(path, source)?;
    }

    for &(path, _) in PROJECT_TEMPLATES {
        let content = engine.render(path, &context)?;

        plan.add_file(path, content)?;
    }

    Ok(plan)
}

#[cfg(test)]
mod tests;
