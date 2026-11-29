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
