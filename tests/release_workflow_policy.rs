//! Release-approval invariants, checked on the parsed YAML tree of the checked-in workflows.
//!
//! Scope and limits: these tests read workflow files on this branch only. They cannot see
//! repository/organisation settings (environment reviewers, secret repository access, branch or
//! tag protection) and do not look inside reusable workflows or actions from other repositories.
//! Checks marked `STATIC HEURISTIC` are best-effort guards against accidental drift, not enforced
//! security. Each checker has mutation tests that must stay red if the checker is removed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use yaml_rust2::{Yaml, YamlLoader, yaml::Hash};

const CHAIN: [&str; 6] = [
    "validate",
    "ci",
    "build",
    "verify-notices",
    "publish-release",
    "update-homebrew-tap",
];

// ---- tree helpers -------------------------------------------------------------------------

fn key(k: &str) -> Yaml {
    Yaml::String(k.to_owned())
}

fn get<'a>(y: &'a Yaml, k: &str) -> Option<&'a Yaml> {
    y.as_hash()?.get(&key(k))
}

fn get_mut<'a>(y: &'a mut Yaml, k: &str) -> Option<&'a mut Yaml> {
    y.as_mut_hash()?.get_mut(&key(k))
}

fn keys(y: &Yaml) -> Vec<String> {
    y.as_hash().map_or_default(|h| {
        h.keys()
            .filter_map(|k| k.as_str().map(str::to_owned))
            .collect()
    })
}

/// Scalar rendered as text (`true` and `1` included), so typed and quoted YAML compare equally.
fn text(y: &Yaml) -> Option<String> {
    match y {
        Yaml::String(s) | Yaml::Real(s) => Some(s.clone()),
        Yaml::Boolean(b) => Some(b.to_string()),
        Yaml::Integer(i) => Some(i.to_string()),
        _ => None,
    }
}

/// Environment name from either `environment: x` or `environment: {name: x}`.
fn env_name(y: &Yaml) -> Option<String> {
    get(y, "name").and_then(text).or_else(|| text(y))
}

fn needs(job: &Yaml) -> Vec<String> {
    match get(job, "needs") {
        Some(Yaml::String(s)) => vec![s.clone()],
        Some(Yaml::Array(a)) => a.iter().filter_map(text).collect(),
        _ => vec![],
    }
}

fn steps(job: &Yaml) -> &[Yaml] {
    match get(job, "steps") {
        Some(Yaml::Array(a)) => a,
        _ => &[],
    }
}

/// Action reference without the `@ref` suffix.
fn uses(step: &Yaml) -> &str {
    get(step, "uses")
        .and_then(Yaml::as_str)
        .map_or("", |u| u.split('@').next().unwrap_or(""))
}

fn with<'a>(step: &'a Yaml, k: &str) -> Option<&'a Yaml> {
    get(step, "with").and_then(|w| get(w, k))
}

fn is_action(step: &Yaml, name: &str) -> bool {
    uses(step) == format!("KyrboForge/actions/{name}")
}

// ---- loading and discovery ----------------------------------------------------------------

fn parse(src: &str) -> Yaml {
    let mut docs = YamlLoader::load_from_str(src).expect("workflow is valid YAML");
    assert_eq!(docs.len(), 1, "workflow must be a single YAML document");
    docs.remove(0)
}

fn workflow_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows")
}

/// Every `.yml` and `.yaml` file in `dir`, sorted by name.
fn discover(dir: &Path) -> Vec<(String, Yaml)> {
    let mut found: Vec<_> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "yml" || e == "yaml"))
        .map(|p| {
            let src = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                parse(&src),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn real(name: &str) -> Yaml {
    parse(&fs::read_to_string(workflow_dir().join(name)).unwrap())
}

fn job_mut<'a>(wf: &'a mut Yaml, name: &str) -> &'a mut Yaml {
    get_mut(get_mut(wf, "jobs").unwrap(), name).unwrap()
}

fn step_mut<'a>(wf: &'a mut Yaml, job: &str, action: &str) -> &'a mut Yaml {
    let Some(Yaml::Array(steps)) = get_mut(job_mut(wf, job), "steps") else {
        panic!("{job} has no steps");
    };
    steps
        .iter_mut()
        .find(|s| is_action(s, action))
        .expect("step exists")
}

fn set(y: &mut Yaml, k: &str, v: Yaml) {
    y.as_mut_hash().unwrap().insert(key(k), v);
}

// ---- checkers (each returns every violation found) ----------------------------------------

fn finish(errs: Vec<String>) -> Result<(), Vec<String>> {
    if errs.is_empty() { Ok(()) } else { Err(errs) }
}

/// Reject any `if` and any truthy `continue-on-error` on a job or step. The real release jobs
/// have no conditions today, so none are allowed; this subsumes `always()`, `failure()`,
/// `cancelled()`, negations and constant `false`.
fn check_unconditional(label: &str, node: &Yaml, errs: &mut Vec<String>) {
    if let Some(c) = get(node, "if") {
        errs.push(format!(
            "{label}: `if` ({c:?}) is not allowed on release jobs/steps"
        ));
    }
    if let Some(c) = get(node, "continue-on-error")
        && text(c).as_deref() != Some("false")
    {
        errs.push(format!(
            "{label}: `continue-on-error` ({c:?}) is not allowed"
        ));
    }
}

fn jobs(wf: &Yaml) -> &Yaml {
    get(wf, "jobs").expect("workflow has jobs")
}

fn ancestors(wf: &Yaml, job: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![job.to_owned()];
    while let Some(j) = todo.pop() {
        for n in get(jobs(wf), &j).map_or_default(needs) {
            if seen.insert(n.clone()) {
                todo.push(n);
            }
        }
    }
    seen
}

fn check_release(wf: &Yaml) -> Result<(), Vec<String>> {
    let mut errs = vec![];
    check_triggers(wf, &mut errs);
    check_graph(wf, &mut errs);
    check_execution(wf, &mut errs);
    check_conditions(wf, &mut errs);
    check_publish_order(wf, &mut errs);
    check_exact_tag(wf, &mut errs);
    check_privilege(wf, &mut errs);
    finish(errs)
}

fn check_triggers(wf: &Yaml, errs: &mut Vec<String>) {
    // 2. Trigger: push of v* tags only.
    let on = get(wf, "on");
    if on.map(keys) != Some(vec!["push".to_owned()]) {
        errs.push("release.yml must trigger only on `push`".into());
    }
    let push = on.and_then(|o| get(o, "push"));
    if push.map(keys) != Some(vec!["tags".to_owned()]) {
        errs.push("`push` must contain only `tags` (no branches/paths)".into());
    }
    let tags = push.and_then(|p| get(p, "tags")).and_then(Yaml::as_vec);
    if tags.map(|t| t.iter().filter_map(text).collect::<Vec<_>>()) != Some(vec!["v*".to_owned()]) {
        errs.push("`push.tags` must be exactly ['v*']".into());
    }
}

fn check_graph(wf: &Yaml, errs: &mut Vec<String>) {
    // 3. Job graph with exact edges, plus transitive reachability.
    let all: Vec<String> = keys(jobs(wf));
    if all.iter().map(String::as_str).collect::<BTreeSet<_>>()
        != CHAIN.iter().copied().collect::<BTreeSet<_>>()
    {
        errs.push(format!("unexpected job set: {all:?}"));
    }
    let edges: [(&str, &[&str]); 5] = [
        ("ci", &["validate"]),
        ("build", &["ci"]),
        ("verify-notices", &["build"]),
        ("publish-release", &["build", "verify-notices"]),
        ("update-homebrew-tap", &["publish-release"]),
    ];
    for (job, want) in edges {
        let got: BTreeSet<_> = get(jobs(wf), job)
            .map_or_default(needs)
            .into_iter()
            .collect();
        if got != want.iter().map(|s| (*s).to_owned()).collect() {
            errs.push(format!(
                "{job}.needs must be exactly {want:?}, found {got:?}"
            ));
        }
    }
    if get(jobs(wf), "validate").is_some_and(|j| get(j, "needs").is_some()) {
        errs.push("validate must be the root job (no needs)".into());
    }
    let anc = ancestors(wf, "publish-release");
    for dep in ["validate", "ci", "build", "verify-notices"] {
        if !anc.contains(dep) {
            errs.push(format!("publish-release must transitively depend on {dep}"));
        }
    }
}

fn check_execution(wf: &Yaml, errs: &mut Vec<String>) {
    // 3b. What the jobs execute, not just how they are wired.
    let ci = get(jobs(wf), "ci")
        .and_then(|j| get(j, "uses"))
        .and_then(Yaml::as_str);
    if ci != Some("./.github/workflows/ci.yml") {
        errs.push(format!(
            "ci.uses must be ./.github/workflows/ci.yml, found {ci:?}"
        ));
    }

    let build = get(jobs(wf), "build");
    let b_uses = build.and_then(|j| get(j, "uses")).and_then(Yaml::as_str);
    let pinned = b_uses
        .and_then(|u| u.strip_prefix("KyrboForge/actions/.github/workflows/rust-release.yml@"))
        .is_some_and(|r| r.len() == 40 && r.bytes().all(|c| c.is_ascii_hexdigit()));
    if !pinned {
        errs.push(format!(
            "build.uses must be KyrboForge/actions/.github/workflows/rust-release.yml@<40-hex sha>, found {b_uses:?}"
        ));
    }
    for (k, want) in [
        ("binary", "aoc"),
        ("tests-already-validated", "true"),
        ("third-party-notices", "required"),
        ("third-party-notices-config", ".github/about.toml"),
    ] {
        let got = build
            .and_then(|j| get(j, "with"))
            .and_then(|w| get(w, k))
            .and_then(text);
        if got.as_deref() != Some(want) {
            errs.push(format!("build.with.{k} must be {want:?}, found {got:?}"));
        }
    }

    let Some(vn) = get(jobs(wf), "verify-notices") else {
        return; // reported by check_graph
    };
    let s = steps(vn);
    let dir = s.get(1).and_then(|st| with(st, "path")).and_then(text);
    let ok = s.len() == 4
        && uses(&s[0]) == "actions/checkout"
        && uses(&s[1]) == "actions/download-artifact"
        && dir.is_some()
        && with(&s[1], "merge-multiple").and_then(text).as_deref() == Some("true")
        && is_action(&s[2], "verify-release-assets")
        && with(&s[2], "count").and_then(text).as_deref() == Some("6")
        && with(&s[2], "directory").and_then(text) == dir
        && get(&s[3], "run").and_then(Yaml::as_str).is_some_and(|r| {
            r.split_whitespace().collect::<Vec<_>>()
                == [
                    ".github/scripts/verify-release-notices.sh",
                    "\"$RUNNER_TEMP/release-dist\"",
                    "\"$GITHUB_WORKSPACE\"",
                ]
        });
    if !ok {
        errs.push(
            "verify-notices steps must be, in order: checkout, download-artifact (path, merge-multiple), \
             verify-release-assets (count 6, same directory), run verify-release-notices.sh with release-dist and workspace"
                .into(),
        );
    }
}

fn check_conditions(wf: &Yaml, errs: &mut Vec<String>) {
    // 4. No failure-bypassing conditions on any job or step.
    for (name, job) in jobs(wf).as_hash().into_iter().flatten() {
        let name = name.as_str().unwrap_or("?");
        check_unconditional(name, job, errs);
        for (i, step) in steps(job).iter().enumerate() {
            check_unconditional(&format!("{name}.steps[{i}]"), step, errs);
        }
    }
}

fn check_publish_order(wf: &Yaml, errs: &mut Vec<String>) {
    // 5. publish-release step order, matched on `uses`/`with` values.
    if let Some(publish) = get(jobs(wf), "publish-release") {
        let find = |pred: &dyn Fn(&Yaml) -> bool| steps(publish).iter().position(pred);
        let mode = |s: &Yaml, m: &str| {
            is_action(s, "github-release") && with(s, "mode").and_then(Yaml::as_str) == Some(m)
        };
        let order = [
            find(&|s| is_action(s, "verify-release-assets")),
            find(&|s| mode(s, "draft")),
            find(&|s| is_action(s, "publish-rust-crate")),
            find(&|s| mode(s, "publish")),
        ];
        match order.into_iter().collect::<Option<Vec<_>>>() {
            Some(o) if o.is_sorted_by(|a, b| a < b) => {}
            other => errs.push(format!(
                "publish-release must run verify-release-assets, draft, publish-rust-crate, publish in order; found {other:?}"
            )),
        }
    } else {
        errs.push("missing publish-release".into());
    }
}

fn check_exact_tag(wf: &Yaml, errs: &mut Vec<String>) {
    // 6. Exact tag. There is no explicit tag input: validation and checkouts rely on the tag-push
    //    event, so pin that nothing re-points them. STATIC HEURISTIC: what validate-rust-release
    //    does with the ref lives in the external action and is not verified here.
    if let Some(validate) = get(jobs(wf), "validate") {
        let has = |name: &str| steps(validate).iter().any(|s| is_action(s, name));
        if !has("validate-rust-release") {
            errs.push("validate must run validate-rust-release".into());
        }
    }
    for (name, job) in jobs(wf).as_hash().into_iter().flatten() {
        for step in steps(job).iter().filter(|s| uses(s) == "actions/checkout") {
            for k in ["ref", "repository"] {
                if with(step, k).is_some() {
                    errs.push(format!(
                        "{}: checkout must not override `{k}` (exact pushed tag)",
                        name.as_str().unwrap_or("?")
                    ));
                }
            }
        }
    }
    let prefix = get(jobs(wf), "build").and_then(|b| with_input(b, "asset-prefix"));
    if prefix.is_none_or(|p| !p.contains("github.ref_name")) {
        errs.push("build asset-prefix must derive from github.ref_name".into());
    }
    let group = get(wf, "concurrency")
        .and_then(|c| get(c, "group"))
        .and_then(Yaml::as_str);
    if group.is_none_or(|g| !g.contains("github.ref")) {
        errs.push("concurrency group must be keyed by github.ref".into());
    }
}

fn check_privilege(wf: &Yaml, errs: &mut Vec<String>) {
    // 7. Privilege.
    if get(wf, "permissions").map(perms) != Some(vec![("contents".into(), "read".into())]) {
        errs.push("workflow-level permissions must be exactly contents: read".into());
    }
    for (name, job) in jobs(wf).as_hash().into_iter().flatten() {
        let name = name.as_str().unwrap_or("?");
        let granted = get(job, "permissions").map(perms);
        let env = get(job, "environment");
        if name == "publish-release" {
            let want = vec![
                ("contents".to_owned(), "write".to_owned()),
                ("id-token".into(), "write".into()),
            ];
            if granted.map(sorted) != Some(want) {
                errs.push(
                    "publish-release permissions must be exactly contents: write, id-token: write"
                        .into(),
                );
            }
            if env.and_then(env_name).as_deref() != Some("release") {
                errs.push("publish-release must use environment: release".into());
            }
        } else {
            if granted.is_some_and(|g| g != vec![("contents".to_owned(), "read".to_owned())]) {
                errs.push(format!("{name}: permissions may only be contents: read"));
            }
            if env.is_some() {
                errs.push(format!(
                    "{name}: only publish-release may use an environment"
                ));
            }
        }
    }
    if let Some(tap) = get(jobs(wf), "update-homebrew-tap") {
        let secrets = get(tap, "secrets").map(keys);
        if secrets != Some(vec!["release-app-private-key".to_owned()]) {
            errs.push("update-homebrew-tap may only receive release-app-private-key".into());
        }
    }
}

fn with_input<'a>(job: &'a Yaml, k: &str) -> Option<&'a str> {
    get(job, "with")
        .and_then(|w| get(w, k))
        .and_then(Yaml::as_str)
}

fn perms(y: &Yaml) -> Vec<(String, String)> {
    y.as_hash().map_or_default(|h: &Hash| {
        h.iter()
            .map(|(k, v)| (text(k).unwrap_or_default(), text(v).unwrap_or_default()))
            .collect()
    })
}

fn sorted(mut v: Vec<(String, String)>) -> Vec<(String, String)> {
    v.sort();
    v
}

fn check_prepare(wf: &Yaml) -> Result<(), Vec<String>> {
    let mut errs = vec![];
    if get(wf, "on").map(keys) != Some(vec!["workflow_dispatch".to_owned()]) {
        errs.push("prepare-release.yml must trigger only on workflow_dispatch".into());
    }
    if keys(jobs(wf)) != ["prepare"] {
        errs.push("prepare-release.yml must have only the `prepare` job".into());
    }
    if let Some(job) = get(jobs(wf), "prepare") {
        if get(job, "if").and_then(Yaml::as_str) != Some("github.ref == 'refs/heads/main'") {
            errs.push("prepare must be restricted to refs/heads/main".into());
        }
        if get(job, "environment").and_then(env_name).as_deref() != Some("release-prepare") {
            errs.push("prepare must use environment: release-prepare".into());
        }
    }
    finish(errs)
}

/// Only this dedicated, immutable Sonar workflow may request non-release OIDC.
/// The crate's trusted publisher must remain bound to release.yml, not sonar.yml.
fn is_sonar_oidc_caller(file: &str, wf: &Yaml) -> bool {
    if file != "sonar.yml" || keys(jobs(wf)) != ["quality"] {
        return false;
    }
    let Some(job) = get(jobs(wf), "quality") else {
        return false;
    };
    let allowed_job_keys = ["permissions", "uses", "with"];
    let valid_ref = get(job, "uses")
        .and_then(Yaml::as_str)
        .and_then(|u| {
            u.strip_prefix("KyrboForge/actions/.github/workflows/sonar-rust-oidc.yml@")
        })
        .is_some_and(|r| r.len() == 40 && r.bytes().all(|c| c.is_ascii_hexdigit()));
    let Some(permissions) = get(job, "permissions") else {
        return false;
    };
    let Some(triggers) = get(wf, "on") else {
        return false;
    };
    let allowed_triggers = ["pull_request", "push", "workflow_dispatch"];
    valid_ref
        && keys(job)
            .iter()
            .all(|k| allowed_job_keys.contains(&k.as_str()))
        && keys(permissions).len() == 2
        && get(permissions, "contents").and_then(Yaml::as_str) == Some("read")
        && get(permissions, "id-token").and_then(Yaml::as_str) == Some("write")
        && keys(triggers)
            .iter()
            .all(|k| allowed_triggers.contains(&k.as_str()))
}

/// STATIC HEURISTIC: no workflow other than release.yml/prepare-release.yml mentions release
/// secrets, the release token/publish actions, or the release environments. Only the
/// narrowly validated Sonar caller may additionally grant `id-token: write`.
/// Covers checked-in workflows on this branch only; it says nothing about which repositories the
/// organisation secret or environments are actually available to.
fn check_cross(workflows: &[(String, Yaml)]) -> Result<(), Vec<String>> {
    const FORBIDDEN: [&str; 3] = [
        "RELEASE_APP_PRIVATE_KEY",
        "release-token",
        "publish-rust-crate",
    ];
    fn walk(file: &str, y: &Yaml, errs: &mut Vec<String>) {
        match y {
            Yaml::String(s) => {
                for f in FORBIDDEN.iter().filter(|f| s.contains(**f)) {
                    errs.push(format!("{file}: must not reference {f}"));
                }
            }
            Yaml::Array(a) => a.iter().for_each(|v| walk(file, v, errs)),
            Yaml::Hash(h) => {
                for (k, v) in h {
                    let val = if k.as_str() == Some("environment") {
                        env_name(v)
                    } else {
                        text(v)
                    };
                    match (k.as_str(), val.as_deref()) {
                        (Some("id-token"), Some("write")) => {
                            errs.push(format!("{file}: must not grant id-token: write"));
                        }
                        (Some("environment"), Some("release" | "release-prepare")) => {
                            errs.push(format!("{file}: must not use release environments"));
                        }
                        _ => {}
                    }
                    walk(file, k, errs);
                    walk(file, v, errs);
                }
            }
            _ => {}
        }
    }
    let mut errs = vec![];
    for (name, wf) in workflows {
        if name != "release.yml" && name != "prepare-release.yml" {
            if is_sonar_oidc_caller(name, wf) {
                // Remove only the validated job-level OIDC grant before walking
                // the entire tree. All other forbidden capabilities stay checked.
                let mut sanitized = wf.clone();
                get_mut(job_mut(&mut sanitized, "quality"), "permissions")
                    .unwrap()
                    .as_mut_hash()
                    .unwrap()
                    .remove(&key("id-token"));
                walk(name, &sanitized, &mut errs);
            } else {
                walk(name, wf, &mut errs);
            }
        }
    }
    finish(errs)
}

// ---- positive tests on the real workflows -------------------------------------------------

fn assert_ok(r: Result<(), Vec<String>>) {
    assert!(r.is_ok(), "{:#?}", r.unwrap_err());
}

fn assert_err(r: Result<(), Vec<String>>, needle: &str) {
    let errs = r.expect_err("mutation must be rejected");
    assert!(
        errs.iter().any(|e| e.contains(needle)),
        "no error mentions {needle:?}: {errs:#?}"
    );
}

#[test]
fn real_release_workflow_satisfies_policy() {
    assert_ok(check_release(&real("release.yml")));
}

#[test]
fn real_prepare_workflow_satisfies_policy() {
    assert_ok(check_prepare(&real("prepare-release.yml")));
}

#[test]
fn real_workflows_keep_release_capabilities_to_themselves() {
    let all = discover(&workflow_dir());
    let names: Vec<_> = all.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"release.yml") && names.contains(&"prepare-release.yml"));
    assert_ok(check_cross(&all));
}

// ---- negative mutation tests --------------------------------------------------------------

#[test]
fn rejects_ci_without_validate_dependency() {
    let mut wf = real("release.yml");
    job_mut(&mut wf, "ci")
        .as_mut_hash()
        .unwrap()
        .remove(&key("needs"));
    assert_err(check_release(&wf), "ci.needs");
}

#[test]
fn rejects_publish_without_verify_notices_dependency() {
    let mut wf = real("release.yml");
    set(
        job_mut(&mut wf, "publish-release"),
        "needs",
        Yaml::Array(vec![key("build")]),
    );
    assert_err(check_release(&wf), "publish-release.needs");
    assert_err(check_release(&wf), "transitively depend on verify-notices");
}

#[test]
fn rejects_always_on_publish() {
    let mut wf = real("release.yml");
    set(
        job_mut(&mut wf, "publish-release"),
        "if",
        key("${{ always() }}"),
    );
    assert_err(check_release(&wf), "publish-release: `if`");
}

#[test]
fn rejects_continue_on_error_on_publish_crate_step() {
    let mut wf = real("release.yml");
    set(
        step_mut(&mut wf, "publish-release", "publish-rust-crate"),
        "continue-on-error",
        Yaml::Boolean(true),
    );
    assert_err(check_release(&wf), "continue-on-error");
}

#[test]
fn rejects_disabled_verify_release_assets_step() {
    let mut wf = real("release.yml");
    set(
        step_mut(&mut wf, "publish-release", "verify-release-assets"),
        "if",
        Yaml::Boolean(false),
    );
    assert_err(check_release(&wf), "publish-release.steps[");
}

#[test]
fn rejects_reordered_publish_steps() {
    let mut wf = real("release.yml");
    let Some(Yaml::Array(s)) = get_mut(job_mut(&mut wf, "publish-release"), "steps") else {
        panic!()
    };
    s.reverse();
    assert_err(check_release(&wf), "in order");
}

#[test]
fn rejects_extra_release_trigger() {
    let mut wf = real("release.yml");
    set(
        get_mut(&mut wf, "on").unwrap(),
        "workflow_dispatch",
        Yaml::Null,
    );
    assert_err(check_release(&wf), "only on `push`");
}

#[test]
fn rejects_branch_trigger_and_checkout_ref_override() {
    let mut wf = real("release.yml");
    let push = get_mut(get_mut(&mut wf, "on").unwrap(), "push").unwrap();
    set(push, "branches", Yaml::Array(vec![key("main")]));
    let checkout = job_mut(&mut wf, "validate");
    let Some(Yaml::Array(s)) = get_mut(checkout, "steps") else {
        panic!()
    };
    set(get_mut(&mut s[0], "with").unwrap(), "ref", key("main"));
    let errs = check_release(&wf).unwrap_err();
    assert!(errs.iter().any(|e| e.contains("only `tags`")));
    assert!(errs.iter().any(|e| e.contains("override `ref`")));
}

#[test]
fn rejects_privilege_outside_publish_release() {
    let mut wf = real("release.yml");
    let mut p = Hash::new();
    p.insert(key("id-token"), key("write"));
    set(job_mut(&mut wf, "build"), "permissions", Yaml::Hash(p));
    set(
        job_mut(&mut wf, "verify-notices"),
        "environment",
        key("release"),
    );
    let errs = check_release(&wf).unwrap_err();
    assert!(errs.iter().any(|e| e.starts_with("build: permissions")));
    assert!(
        errs.iter()
            .any(|e| e.starts_with("verify-notices: only publish-release"))
    );
}

#[test]
fn rejects_prepare_without_main_guard() {
    let mut wf = real("prepare-release.yml");
    job_mut(&mut wf, "prepare")
        .as_mut_hash()
        .unwrap()
        .remove(&key("if"));
    assert_err(check_prepare(&wf), "refs/heads/main");
}

#[test]
fn discovery_includes_yaml_extension_and_cross_check_flags_it() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("ok.yml"), "name: ok\non: push\njobs: {}\n").unwrap();
    fs::write(dir.path().join("note.txt"), "RELEASE_APP_PRIVATE_KEY").unwrap();
    fs::write(
        dir.path().join("sneaky.yaml"),
        "name: s\non: push\njobs:\n  j:\n    runs-on: x\n    steps:\n      - run: echo ${{ secrets.RELEASE_APP_PRIVATE_KEY }}\n",
    )
    .unwrap();
    let found = discover(dir.path());
    let names: Vec<_> = found.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["ok.yml", "sneaky.yaml"]);
    assert_err(
        check_cross(&found),
        "sneaky.yaml: must not reference RELEASE_APP_PRIVATE_KEY",
    );
}

#[test]
fn cross_check_flags_id_token_and_release_environment() {
    let src = "on: push\njobs:\n  j:\n    environment: release\n    permissions:\n      id-token: write\n";
    let found = vec![("x.yml".to_owned(), parse(src))];
    let errs = check_cross(&found).unwrap_err();
    assert!(errs.iter().any(|e| e.contains("id-token")));
    assert!(errs.iter().any(|e| e.contains("release environments")));
}

#[test]
fn sonar_oidc_exception_is_narrow() {
    let name = "sonar.yml".to_owned();
    let wf = real("sonar.yml");
    assert_ok(check_cross(&[(name.clone(), wf.clone())]));

    let mut unpinned = wf.clone();
    set(
        job_mut(&mut unpinned, "quality"),
        "uses",
        key("KyrboForge/actions/.github/workflows/sonar-rust-oidc.yml@main"),
    );
    assert_err(check_cross(&[(name.clone(), unpinned)]), "id-token");

    let mut privileged = wf.clone();
    set(
        get_mut(job_mut(&mut privileged, "quality"), "permissions").unwrap(),
        "contents",
        key("write"),
    );
    assert_err(check_cross(&[(name.clone(), privileged)]), "id-token");

    let mut unsafe_trigger = wf.clone();
    set(
        get_mut(&mut unsafe_trigger, "on").unwrap(),
        "pull_request_target",
        Yaml::Null,
    );
    assert_err(check_cross(&[(name.clone(), unsafe_trigger)]), "id-token");

    let mut top_level = wf.clone();
    set(
        get_mut(&mut top_level, "permissions").unwrap(),
        "id-token",
        key("write"),
    );
    assert_err(check_cross(&[(name, top_level)]), "id-token");
}

#[test]
fn parser_keeps_on_as_string_key() {
    assert!(
        get(&real("release.yml"), "on").is_some(),
        "YAML 1.2: `on` is a string key"
    );
}

fn set_in(y: &mut Yaml, section: &str, k: &str, v: Yaml) {
    set(get_mut(y, section).unwrap(), k, v);
}

fn verify_step(wf: &mut Yaml, i: usize) -> &mut Yaml {
    let Some(Yaml::Array(s)) = get_mut(job_mut(wf, "verify-notices"), "steps") else {
        panic!("no steps");
    };
    &mut s[i]
}

fn verify_steps(wf: &mut Yaml) -> &mut Vec<Yaml> {
    let Some(Yaml::Array(s)) = get_mut(job_mut(wf, "verify-notices"), "steps") else {
        panic!("no steps");
    };
    s
}

#[test]
fn rejects_ci_replaced_with_other_workflow() {
    for other in [
        "./.github/workflows/other.yml",
        "evil/repo/.github/workflows/ci.yml@main",
    ] {
        let mut wf = real("release.yml");
        set(job_mut(&mut wf, "ci"), "uses", key(other));
        assert_err(check_release(&wf), "ci.uses");
    }
}

#[test]
fn rejects_build_replaced_with_other_workflow() {
    for other in [
        "evil/actions/.github/workflows/rust-release.yml@d655039dfeeb8329adefefe7138fbc9fb5a45554",
        "KyrboForge/actions/.github/workflows/other.yml@d655039dfeeb8329adefefe7138fbc9fb5a45554",
        "KyrboForge/actions/.github/workflows/rust-release.yml@main",
    ] {
        let mut wf = real("release.yml");
        set(job_mut(&mut wf, "build"), "uses", key(other));
        assert_err(check_release(&wf), "build.uses");
    }
}

#[test]
fn rejects_build_without_required_notices() {
    let mut wf = real("release.yml");
    get_mut(job_mut(&mut wf, "build"), "with")
        .unwrap()
        .as_mut_hash()
        .unwrap()
        .remove(&key("third-party-notices"));
    assert_err(check_release(&wf), "build.with.third-party-notices");
}

#[test]
fn rejects_build_with_optional_notices_or_changed_inputs() {
    for (k, v) in [
        ("third-party-notices", "optional"),
        ("third-party-notices-config", "other.toml"),
        ("binary", "other"),
        ("tests-already-validated", "false"),
    ] {
        let mut wf = real("release.yml");
        set_in(job_mut(&mut wf, "build"), "with", k, key(v));
        assert_err(check_release(&wf), &format!("build.with.{k}"));
    }
}

#[test]
fn rejects_verify_notices_without_run_step() {
    let mut wf = real("release.yml");
    verify_steps(&mut wf).pop();
    assert_err(check_release(&wf), "verify-notices steps");
}

#[test]
fn rejects_verify_notices_with_replaced_script() {
    for run in [
        "true",
        ".github/scripts/other.sh \"$RUNNER_TEMP/release-dist\" \"$GITHUB_WORKSPACE\"",
    ] {
        let mut wf = real("release.yml");
        set(verify_step(&mut wf, 3), "run", key(run));
        assert_err(check_release(&wf), "verify-notices steps");
    }
}

#[test]
fn rejects_verify_notices_without_download_or_asset_check() {
    for i in [1, 2] {
        let mut wf = real("release.yml");
        verify_steps(&mut wf).remove(i);
        assert_err(check_release(&wf), "verify-notices steps");
    }
}

#[test]
fn rejects_verify_notices_with_changed_asset_count_or_directory() {
    for (k, v) in [("count", "5"), ("directory", "elsewhere")] {
        let mut wf = real("release.yml");
        set_in(verify_step(&mut wf, 2), "with", k, key(v));
        assert_err(check_release(&wf), "verify-notices steps");
    }
}

#[test]
fn rejects_verify_notices_run_before_download() {
    let mut wf = real("release.yml");
    verify_steps(&mut wf).swap(1, 3);
    assert_err(check_release(&wf), "verify-notices steps");
}

#[test]
fn rejects_mapping_form_environment_on_non_publish_job() {
    let mut wf = real("release.yml");
    let mut env = Hash::new();
    env.insert(key("name"), key("release"));
    set(job_mut(&mut wf, "build"), "environment", Yaml::Hash(env));
    assert_err(check_release(&wf), "build: only publish-release");
}

#[test]
fn cross_check_flags_mapping_form_release_environment() {
    let src = "on: push\njobs:\n  j:\n    environment:\n      name: release-prepare\n";
    let found = vec![("x.yaml".to_owned(), parse(src))];
    assert_err(check_cross(&found), "release environments");
}
