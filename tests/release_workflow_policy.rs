//! Static release-approval invariants, checked by scanning workflow files as text.

use std::fs;
use std::path::Path;

fn workflow(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".github/workflows")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Lines nested under a top-level key such as `on:` or `jobs:`.
fn section<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let header = format!("{key}:");
    let mut lines = text.lines().skip_while(|l| l.trim_end() != header);
    lines.next();
    lines
        .take_while(|l| l.trim().is_empty() || indent(l) > 0)
        .collect()
}

/// Lines of one job under `jobs:`, including its header.
fn job<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("  {name}:");
    let jobs = section(text, "jobs");
    let mut lines = jobs.into_iter().skip_while(|l| l.trim_end() != header);
    let first = lines.next().unwrap_or_else(|| panic!("missing job {name}"));
    let rest =
        lines.take_while(|l| l.trim().is_empty() || l.trim().starts_with('#') || indent(l) > 2);
    std::iter::once(first).chain(rest).collect()
}

fn has_line(lines: &[&str], wanted: &str) -> bool {
    lines.iter().any(|l| l.trim() == wanted)
}

fn needs(job: &[&str]) -> Vec<String> {
    let at = job
        .iter()
        .position(|l| l.starts_with("    needs:"))
        .expect("job has needs");
    let inline = job[at].trim_start_matches(' ').trim_start_matches("needs:");
    let mut out: Vec<String> = inline
        .trim()
        .trim_matches(['[', ']'])
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    out.extend(
        job[at + 1..]
            .iter()
            .map_while(|l| l.trim().strip_prefix("- "))
            .map(|s| s.trim().to_owned()),
    );
    out
}

fn all_workflows() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows");
    let mut found: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| Path::new(n).extension().is_some_and(|e| e == "yml"))
        .map(|n| {
            let text = workflow(&n);
            (n, text)
        })
        .collect();
    found.sort();
    found
}

#[test]
fn release_triggers_only_on_version_tag_push() {
    let text = workflow("release.yml");
    let on = section(&text, "on");
    let keys: Vec<_> = on
        .iter()
        .filter(|l| indent(l) == 2 && !l.trim().is_empty())
        .map(|l| l.trim())
        .collect();
    assert_eq!(keys, ["push:"], "release.yml must trigger only on push");
    assert!(
        has_line(&on, "tags: ['v*']"),
        "push must be limited to v* tags"
    );
    assert!(!on.iter().any(|l| l.contains("branches")));
}

#[test]
fn only_publish_release_is_privileged_and_gated_by_environment() {
    let text = workflow("release.yml");
    assert!(
        text.lines().any(|l| l == "permissions:")
            && has_line(&section(&text, "permissions"), "contents: read"),
        "top-level permissions must be contents: read"
    );
    let publish = job(&text, "publish-release");
    assert!(has_line(&publish, "environment: release"));
    assert!(has_line(&publish, "contents: write"));
    assert!(has_line(&publish, "id-token: write"));
    let privileged = |l: &str| l.contains("contents: write") || l.contains("id-token: write");
    assert_eq!(
        text.lines().filter(|l| privileged(l)).count(),
        publish.iter().filter(|l| privileged(l)).count(),
        "write permissions must exist only in publish-release"
    );
}

#[test]
fn publish_release_depends_on_ci_and_orders_its_steps() {
    let text = workflow("release.yml");
    // publish-release reaches ci through build today, so check the chain.
    let publish = job(&text, "publish-release");
    assert!(needs(&publish).contains(&"build".to_owned()));
    let build = job(&text, "build");
    assert!(needs(&build).contains(&"ci".to_owned()));
    assert!(has_line(
        &job(&text, "ci"),
        "uses: ./.github/workflows/ci.yml"
    ));

    let body = publish.join("\n");
    let order: Vec<usize> = [
        "verify-release-assets@",
        "mode: draft",
        "publish-rust-crate@",
        "mode: publish",
    ]
    .iter()
    .map(|marker| {
        body.find(marker)
            .unwrap_or_else(|| panic!("missing {marker}"))
    })
    .collect();
    assert!(order.is_sorted(), "release steps out of order: {order:?}");
}

#[test]
fn prepare_release_is_manual_and_main_only() {
    let text = workflow("prepare-release.yml");
    let on = section(&text, "on");
    let keys: Vec<_> = on
        .iter()
        .filter(|l| indent(l) == 2 && !l.trim().is_empty())
        .map(|l| l.trim())
        .collect();
    assert_eq!(keys, ["workflow_dispatch:"]);
    let prepare = job(&text, "prepare");
    assert!(has_line(&prepare, "environment: release-prepare"));
    assert!(has_line(&prepare, "if: github.ref == 'refs/heads/main'"));
}

#[test]
fn homebrew_update_waits_for_publish() {
    let text = workflow("release.yml");
    assert!(needs(&job(&text, "update-homebrew-tap")).contains(&"publish-release".to_owned()));
}

#[test]
fn release_capabilities_stay_in_release_workflows() {
    for (name, text) in all_workflows() {
        if name == "release.yml" || name == "prepare-release.yml" {
            continue;
        }
        for forbidden in [
            "id-token: write",
            "RELEASE_APP_PRIVATE_KEY",
            "publish-rust-crate",
            "github-release",
        ] {
            assert!(
                !text.contains(forbidden),
                "{name} must not contain {forbidden}"
            );
        }
        assert!(
            !section(&text, "on")
                .iter()
                .any(|l| l.trim() == "tags:" || l.trim().starts_with("tags:")),
            "{name} must not trigger on tags"
        );
    }
}
