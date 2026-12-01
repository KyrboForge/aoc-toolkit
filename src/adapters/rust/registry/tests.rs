use super::*;

#[test]
fn renders_empty_registry() {
    let years = BTreeSet::new();

    let rendered = render_registry(&years, "").unwrap();

    assert!(rendered.contains("// aoc-toolkit: years="));

    let parsed = parse_registry(&rendered, "", Path::new("registry.rs")).unwrap();

    assert_eq!(parsed, years);
}

#[test]
fn registry_round_trip() {
    let years = BTreeSet::from([2026, 2024, 2025]);

    let rendered = render_registry(&years, "").unwrap();

    assert!(rendered.contains("// aoc-toolkit: years=2024,2025,2026"));

    let parsed = parse_registry(&rendered, "", Path::new("registry.rs")).unwrap();

    assert_eq!(parsed, years);
}

#[test]
fn supports_custom_year_prefix() {
    let years = BTreeSet::from([2026]);

    let rendered = render_registry(&years, "aoc").unwrap();

    assert!(rendered.contains("#[path = \"aoc2026/mod.rs\"]"));

    let parsed = parse_registry(&rendered, "aoc", Path::new("registry.rs")).unwrap();

    assert_eq!(parsed, years);
}

#[test]
fn rejects_manually_modified_registry() {
    let years = BTreeSet::from([2026]);

    let mut rendered = render_registry(&years, "").unwrap();

    rendered.push_str("\npub mod custom;\n");

    assert!(matches!(
        parse_registry(&rendered, "", Path::new("registry.rs"),),
        Err(ScaffoldError::InvalidManagedFile(_))
    ));
}

#[test]
fn rejects_invalid_year_prefix() {
    let years = BTreeSet::from([2026]);

    assert!(matches!(
        render_registry(&years, "../"),
        Err(ScaffoldError::InvalidYearPrefix(_))
    ));
}

#[test]
fn year_round_trip() {
    let days = BTreeSet::from([3, 1, 2]);

    let rendered = render_year(2026, &days).unwrap();

    assert!(rendered.contains("// aoc-toolkit: year=2026;days=1,2,3"));

    let parsed = parse_year(&rendered, 2026, Path::new("2026/mod.rs")).unwrap();

    assert_eq!(parsed, days);
}

#[test]
fn rejects_modified_year_registry() {
    let days = BTreeSet::from([1, 2]);

    let rendered = render_year(2026, &days)
        .unwrap()
        .replace("1 => day1", "1 => custom");

    assert!(matches!(
        parse_year(&rendered, 2026, Path::new("2026/mod.rs"),),
        Err(ScaffoldError::InvalidManagedFile(_))
    ));
}

#[test]
fn supports_windows_line_endings() {
    let years = BTreeSet::from([2026]);

    let rendered = render_registry(&years, "")
        .unwrap()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");

    let parsed = parse_registry(&rendered, "", Path::new("registry.rs")).unwrap();

    assert_eq!(parsed, years);
}

// This is the migrated registry shape reported by a user, including a custom
// year prefix, blank metadata, compact module declarations and no final comma.
const LEGACY_REGISTRY: &str = r#"// Managed by AOC Toolkit. Do not edit manually.
// aoc-toolkit: years=

use aoc_toolkit::core::Registry;

#[path = "aoc2015/mod.rs"]
mod y2015;
#[path = "aoc2022/mod.rs"]
mod y2022;
#[path = "aoc2023/mod.rs"]
mod y2023;

#[rustfmt::skip]
pub static REGISTRY: Registry = Registry::new(&[
    y2015::DAYS,
    y2022::DAYS,
    y2023::DAYS
]);
"#;

#[test]
fn recovers_legacy_registry_with_missing_metadata_and_comma() {
    for source in [
        LEGACY_REGISTRY.to_owned(),
        LEGACY_REGISTRY.replace("years=", "years=2015,2022,2023"),
        LEGACY_REGISTRY.replace("years=", "years=2015"),
        LEGACY_REGISTRY.replace('\n', "\r\n"),
    ] {
        assert_eq!(
            parse_registry(&source, "aoc", Path::new("registry.rs")).unwrap(),
            BTreeSet::from([2015, 2022, 2023])
        );
    }
}

#[test]
fn rejects_inconsistent_or_custom_legacy_registry() {
    for source in [
        LEGACY_REGISTRY.replace("years=", "years=2024"),
        LEGACY_REGISTRY.replace("aoc2022/mod.rs", "custom2022/mod.rs"),
        LEGACY_REGISTRY.replace("y2022::DAYS,", ""),
        LEGACY_REGISTRY.replace("y2022::DAYS,", "y2022::DAYS, y2022::DAYS,"),
        LEGACY_REGISTRY.replace("y2022::DAYS", "y2022: :DAYS"),
        LEGACY_REGISTRY.replace("mod y2022;", "mod y2022; // keep me"),
        LEGACY_REGISTRY.replace(MANAGED_HEADER, "// User-owned registry"),
    ] {
        assert!(matches!(
            parse_registry(&source, "aoc", Path::new("registry.rs")),
            Err(ScaffoldError::InvalidManagedFile(_))
        ));
    }
}

#[test]
fn recovers_compact_year_registry() {
    let source = "// Managed by AOC Toolkit. Do not edit manually.\n\
// aoc-toolkit: year=2022;days=\n\
use aoc_toolkit::year;\n\
#[rustfmt::skip]\n\
year!(2022, 1 => day1, 7 => day7);\n";

    for source in [
        source.to_owned(),
        source.replace("days=", "days=1,7"),
        source.replace("days=", "days=1"),
        source.replace('\n', "\r\n"),
    ] {
        assert_eq!(
            parse_year(&source, 2022, Path::new("aoc2022/mod.rs")).unwrap(),
            BTreeSet::from([1, 7])
        );
    }
}

#[test]
fn rejects_inconsistent_or_custom_year_registry() {
    let source = render_year(2022, &BTreeSet::from([1, 7])).unwrap();

    for source in [
        source.replace("days=1,7", "days=1,2,7"),
        source.replace("year!(2022,", "year!(2023,"),
        source.replace("7 => day7", "7 => day8"),
        source.replace("7 => day7", "7 = > day7"),
        source.replace("7 => day7,", "7 => day7, 7 => day7,"),
        source.replace("7 => day7", "26 => day26"),
        source.replace("7 => day7,", "7 => day7, // keep me"),
    ] {
        assert!(matches!(
            parse_year(&source, 2022, Path::new("aoc2022/mod.rs")),
            Err(ScaffoldError::InvalidManagedFile(_))
        ));
    }
}
