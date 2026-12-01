use crate::application::init::InitOptions;
use crate::scaffold::{
    error::ScaffoldError,
    filesystem::ScaffoldPlan,
    template::TemplateEngine,
    templates::{SHARED_PROJECT_TEMPLATES, TemplateDefinition},
};
use serde::Serialize;
use std::collections::BTreeSet;

use crate::project::Project;
use crate::scaffold::filesystem::read_file;

use super::registry::{parse_registry, parse_year, render_registry, render_year};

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

const DAY_TEMPLATE: &str = include_str!("../../../templates/rust/puzzle/day.rs.j2");

#[derive(Debug, Serialize)]
struct DayTemplateContext {
    year: usize,
    day: usize,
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

    let templates = SHARED_PROJECT_TEMPLATES.iter().chain(PROJECT_TEMPLATES);

    for &(path, source) in templates.clone() {
        engine.register(path, source)?;
    }

    for &(path, _) in templates {
        let rendered = engine.render(path, &context)?;

        plan.add_file(path, rendered)?;
    }

    let registry = render_registry(&BTreeSet::new(), context.year_prefix)?;

    plan.add_file("src/registry.rs", registry)?;

    Ok(plan)
}

/// Builds a scaffold plan for a new puzzle solver.
///
/// The year and day must be validated by the application layer.
///
/// # Errors
///
/// Returns an error if the managed registry is invalid,
/// the day is already registered or a template cannot be rendered.
pub(crate) fn build_new_plan(
    project: &Project,
    year: usize,
    day: usize,
) -> Result<ScaffoldPlan, ScaffoldError> {
    let settings = &project.config.project;

    let registry_path = settings.solutions.join("registry.rs");

    let registry_source = read_file(&project.root, &registry_path)?;

    let mut years = parse_registry(&registry_source, &settings.year_prefix, &registry_path)?;

    let year_dir = settings
        .solutions
        .join(format!("{}{year}", settings.year_prefix));

    let year_path = year_dir.join("mod.rs");
    let day_path = year_dir.join(format!("day{day}.rs"));

    let mut plan = ScaffoldPlan::default();

    if years.insert(year) {
        let days = BTreeSet::from([day]);

        plan.add_file(day_path, render_day(year, day)?)?;

        plan.add_file(year_path, render_year(year, &days)?)?;
    } else {
        let year_source = read_file(&project.root, &year_path)?;

        let mut days = parse_year(&year_source, year, &year_path)?;

        if !days.insert(day) {
            return Err(ScaffoldError::DayAlreadyRegistered { year, day });
        }

        plan.add_file(day_path, render_day(year, day)?)?;

        plan.update_file(year_path, year_source, render_year(year, &days)?)?;
    }

    // Repair recoverable registry metadata even when adding to an existing
    // year. Do not rewrite an already canonical registry (including CRLF).
    let rendered_registry = render_registry(&years, &settings.year_prefix)?;
    if !registry_source.lines().eq(rendered_registry.lines()) {
        plan.update_file(registry_path, registry_source, rendered_registry)?;
    }

    Ok(plan)
}

fn render_day(year: usize, day: usize) -> Result<String, ScaffoldError> {
    let mut engine = TemplateEngine::new();

    engine.register("day", DAY_TEMPLATE)?;

    Ok(engine.render("day", DayTemplateContext { year, day })?)
}

#[cfg(test)]
mod tests;
