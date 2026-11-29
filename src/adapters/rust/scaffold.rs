use serde::Serialize;
use crate::application::init::InitOptions;
use crate::scaffold::{
    error::ScaffoldError,
    filesystem::ScaffoldPlan,
    template::TemplateEngine,
    templates::{TemplateDefinition, SHARED_PROJECT_TEMPLATES},
};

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


const PROJECT_TEMPLATES: &[TemplateDefinition] = &[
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
];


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

    let templates = SHARED_PROJECT_TEMPLATES
        .iter()
        .chain(PROJECT_TEMPLATES);

    for &(path, source) in templates.clone() {
        engine.register(path, source)?;
    }

    for &(path, _) in templates {
        let content = engine.render(path, &context)?;

        plan.add_file(path, content)?;
    }

    Ok(plan)
}

#[cfg(test)]
mod tests;
