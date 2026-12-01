use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;

use crate::scaffold::{error::ScaffoldError, template::TemplateEngine};

const REGISTRY_TEMPLATE: &str = include_str!("../../../templates/rust/project/registry.rs.j2");

const YEAR_TEMPLATE: &str = include_str!("../../../templates/rust/puzzle/year.rs.j2");

const MANAGED_HEADER: &str = "// Managed by AOC Toolkit. Do not edit manually.";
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

// Accept only the small Rust token vocabulary used by the managed templates.
// Keep identifiers, string literals and compound punctuation intact: stripping
// all whitespace would also accept malformed or semantically different code.
fn managed_tokens(mut source: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();

    loop {
        source = source.trim_start();
        if source.is_empty() {
            return Some(tokens);
        }

        let first = source.as_bytes()[0];
        let length = if let Some(quoted) = source.strip_prefix('"') {
            quoted.find('"')? + 2
        } else if source.starts_with("::") || source.starts_with("=>") {
            2
        } else if first.is_ascii_alphanumeric() || first == b'_' {
            source
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                .count()
        } else if b"#[]=;()!,&:".contains(&first) {
            1
        } else {
            return None;
        };

        let (token, rest) = source.split_at(length);
        tokens.push(token);
        source = rest;
    }
}

fn managed_body<'a>(
    source: &'a str,
    metadata_prefix: &str,
) -> Option<(BTreeSet<usize>, Vec<&'a str>)> {
    let mut sections = source.splitn(3, '\n');
    if sections.next()?.trim_end() != MANAGED_HEADER {
        return None;
    }

    let metadata = parse_csv(sections.next()?.trim_end().strip_prefix(metadata_prefix)?)?;
    let tokens = managed_tokens(sections.next()?)?;
    Some((metadata, tokens))
}

fn matches_rendered(source: &[&str], rendered: &str, has_entries: bool) -> bool {
    let Some(mut expected) = rendered.splitn(3, '\n').nth(2).and_then(managed_tokens) else {
        return false;
    };

    if source == expected.as_slice() {
        return true;
    }

    // Only the final entry's comma is optional, not the year! macro's
    // mandatory separator after the year when the registry is empty.
    if has_entries && let Some(index) = expected.iter().rposition(|token| *token == ",") {
        expected.remove(index);
        return source == expected.as_slice();
    }

    false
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

    let (metadata, tokens) = managed_body(source, YEARS_PREFIX).ok_or_else(invalid)?;
    let years: BTreeSet<usize> = tokens
        .windows(3)
        .filter_map(|window| match window {
            ["mod", name, ";"] => name.strip_prefix('y')?.parse().ok(),
            _ => None,
        })
        .collect();

    // Missing metadata can be recovered, but never silently discard an
    // existing metadata entry whose corresponding registration is absent.
    if !metadata.is_subset(&years) || !years.iter().all(|year| (2015..=9999).contains(year)) {
        return Err(invalid());
    }

    let rendered = render_registry(&years, year_prefix)?;

    if !matches_rendered(&tokens, &rendered, !years.is_empty()) {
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

    let (metadata, tokens) = managed_body(source, &prefix).ok_or_else(invalid)?;
    let days: BTreeSet<usize> = tokens
        .windows(2)
        .filter_map(|window| match window {
            [day, "=>"] => day.parse().ok(),
            _ => None,
        })
        .collect();

    if !(2015..=9999).contains(&year)
        || !metadata.is_subset(&days)
        || !days.iter().all(|day| (1..=25).contains(day))
    {
        return Err(invalid());
    }

    let rendered = render_year(year, &days)?;

    if !matches_rendered(&tokens, &rendered, !days.is_empty()) {
        return Err(invalid());
    }

    Ok(days)
}

#[cfg(test)]
mod tests;
