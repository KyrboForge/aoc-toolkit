use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use crate::scaffold::{error::ScaffoldError, template::TemplateEngine};

const REGISTRY_TEMPLATE: &str = include_str!("../../../templates/rust/project/registry.rs.j2");

const YEAR_TEMPLATE: &str = include_str!("../../../templates/rust/puzzle/year.rs.j2");

const YEARS_PREFIX: &str = "// aoc-toolkit: years=";

#[derive(Debug, Serialize)]
struct RegistryContext<'a> {
    years: &'a BTreeSet<usize>,
    years_csv: String,
    year_prefix: &'a str,
}

#[derive(Debug, Serialize)]
struct YearContext<'a> {
    year: usize,
    days: &'a BTreeSet<usize>,
    days_csv: String,
}

fn to_csv(values: &BTreeSet<usize>) -> String {
    values
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn parse_csv(value: &str) -> Option<BTreeSet<usize>> {
    if value.is_empty() {
        return Some(BTreeSet::new());
    }

    value
        .split(',')
        .map(str::parse::<usize>)
        .collect::<Result<BTreeSet<_>, _>>()
        .ok()
}

fn validate_year_prefix(prefix: &str) -> Result<(), ScaffoldError> {
    if !prefix
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err(ScaffoldError::InvalidYearPrefix(prefix.to_owned()));
    }

    Ok(())
}

fn matches_rendered(source: &str, rendered: &str) -> bool {
    source.replace("\r\n", "\n").trim_end_matches('\n')
        == rendered.replace("\r\n", "\n").trim_end_matches('\n')
}

pub(super) fn render_registry(
    years: &BTreeSet<usize>,
    year_prefix: &str,
) -> Result<String, ScaffoldError> {
    validate_year_prefix(year_prefix)?;

    let context = RegistryContext {
        years,
        years_csv: to_csv(years),
        year_prefix,
    };

    let mut engine = TemplateEngine::new();

    engine.register("registry", REGISTRY_TEMPLATE)?;

    Ok(engine.render("registry", &context)?)
}

pub(super) fn render_year(year: usize, days: &BTreeSet<usize>) -> Result<String, ScaffoldError> {
    let context = YearContext {
        year,
        days,
        days_csv: to_csv(days),
    };

    let mut engine = TemplateEngine::new();

    engine.register("year", YEAR_TEMPLATE)?;

    Ok(engine.render("year", &context)?)
}

pub(super) fn parse_registry(
    source: &str,
    year_prefix: &str,
    path: &Path,
) -> Result<BTreeSet<usize>, ScaffoldError> {
    let invalid = || ScaffoldError::InvalidManagedFile(path.to_path_buf());

    let years = source
        .lines()
        .nth(1)
        .and_then(|line| line.strip_prefix(YEARS_PREFIX))
        .and_then(parse_csv)
        .ok_or_else(invalid)?;

    if !years.iter().all(|year| (2015..=9999).contains(year)) {
        return Err(invalid());
    }

    let rendered = render_registry(&years, year_prefix)?;

    if !matches_rendered(source, &rendered) {
        return Err(invalid());
    }

    Ok(years)
}

pub(super) fn parse_year(
    source: &str,
    year: usize,
    path: &Path,
) -> Result<BTreeSet<usize>, ScaffoldError> {
    let invalid = || ScaffoldError::InvalidManagedFile(path.to_path_buf());

    let prefix = format!("// aoc-toolkit: year={year};days=");

    let days = source
        .lines()
        .nth(1)
        .and_then(|line| line.strip_prefix(prefix.as_str()))
        .and_then(parse_csv)
        .ok_or_else(invalid)?;

    if !(2015..=9999).contains(&year) || !days.iter().all(|day| (1..=25).contains(day)) {
        return Err(invalid());
    }

    let rendered = render_year(year, &days)?;

    if !matches_rendered(source, &rendered) {
        return Err(invalid());
    }

    Ok(days)
}

#[cfg(test)]
mod tests;
