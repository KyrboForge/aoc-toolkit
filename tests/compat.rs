use aoc_toolkit::core::{Day, Part, RegisteredDay, Registry};

#[derive(Default)]
struct LegacySolver(String);

impl Day for LegacySolver {
    fn parse(&mut self, data: String) {
        self.0 = data;
    }

    fn task1(&self) -> String {
        self.0.clone()
    }

    fn task2(&self) -> String {
        self.0.len().to_string()
    }
}

static DAYS: &[RegisteredDay] = &[RegisteredDay::new::<LegacySolver>(2024, 1)];
static REGISTRY: Registry = Registry::new(&[DAYS]);

#[cfg(feature = "runner")]
const _: fn(&Registry) -> std::process::ExitCode = aoc_toolkit::runner::run;

#[cfg(feature = "client")]
type LegacyInput = Result<(String, aoc_toolkit::InputSource), aoc_toolkit::ClientError>;

#[cfg(feature = "client")]
const _: fn(&mut aoc_toolkit::InputStore, usize, usize) -> LegacyInput =
    aoc_toolkit::InputStore::get_with_source;

#[test]
fn legacy_solver_contract_runs_from_static_registry() {
    let day = REGISTRY.find(2024, 1).unwrap();
    assert_eq!(
        REGISTRY.latest().map(|day| (day.year, day.day)),
        Some((2024, 1))
    );

    let results = day.run("synthetic".to_owned(), Some(Part::Two));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].part, Part::Two);
    assert_eq!(results[0].answer, "9");
}

#[cfg(feature = "cli")]
mod cli {
    use std::{fs, path::Path};

    use aoc_toolkit::benchmark::history::{LocalHistoryStore, RunId};
    use aoc_toolkit::project::{Language, Project, ProjectError};

    // Schema-v1 configuration emitted before progress settings were available.
    const LEGACY_CONFIG: &str = r#"
schema_version = 1

[project]
language = "rust"
solutions = "src"

[runner]
manifest = "Cargo.toml"
profile = "release"
"#;

    #[test]
    fn discovers_legacy_schema_from_nested_directory() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("solutions");
        let nested = root.join("src/2024");
        fs::create_dir_all(&nested).unwrap();

        fs::write(directory.path().join("aoc.toml"), LEGACY_CONFIG).unwrap();
        let config_path = root.join("aoc.toml");
        fs::write(&config_path, LEGACY_CONFIG).unwrap();

        let project = Project::discover(&nested).unwrap();
        assert_eq!(project.root, root.canonicalize().unwrap());
        assert_eq!(project.config.schema_version, 1);
        assert_eq!(project.config.project.language, Language::Rust);
        assert_eq!(project.year_dir(2024), project.root.join("src/2024"));
        assert_eq!(project.manifest_path(), project.root.join("Cargo.toml"));
        assert_eq!(project.config.runner.profile, "release");
        assert_eq!(project.config.runner.binary, None);
        let readme = project.config.progress.readme;
        assert!(!readme.enabled);
        assert_eq!(readme.path, None);
        assert!(!readme.update_on_run);
        assert!(readme.update_on_sync);

        fs::write(
            &config_path,
            LEGACY_CONFIG.replace("schema_version = 1", "schema_version = 2"),
        )
        .unwrap();
        assert!(matches!(
            Project::discover(&nested),
            Err(ProjectError::UnsupportedSchemaVersion {
                found: 2,
                expected: 1
            })
        ));
    }

    // Synthetic history distributed in the beta.1 tag's demo fixtures.
    // Keep the published wire fields independent of the current serializer.
    const BETA_HISTORY: &str = r#"{
  "schema_version": 1,
  "run_id": "20241202T080000000Z-0000000a",
  "recorded_at": "2024-12-02T08:00:00.000Z",
  "toolkit_version": "0.1.0-alpha.5",
  "methodology_version": 1,
  "project": {"id": "aoc-demo", "name": {"status": "unavailable", "value": "not_available"}},
  "language": "rust",
  "profile": "release",
  "runtime": {"status": "available", "value": "rustc 1.90.0"},
  "environment": {
    "os": "linux",
    "arch": "x86_64",
    "hardware": {"status": "available", "value": "demo-machine"}
  },
  "selection": {"year": 2024, "day": 1, "part": null, "all": false, "iterations": 10, "warmup": 1},
  "vcs": {"status": "available", "value": {"revision": "a1b2c3d", "dirty": false}},
  "input_identity": {"status": "available", "value": "demo-lanterns-v1"},
  "parts": [
    {
      "year": 2024, "day": 1, "part": 1,
      "parse": {"status": "measured", "samples": 10,
        "min_ns": 2160, "median_ns": 2400, "mean_ns": 2400, "max_ns": 2880},
      "execute": {"status": "measured", "samples": 10,
        "min_ns": 46800, "median_ns": 52000, "mean_ns": 52000, "max_ns": 62400}
    },
    {
      "year": 2024, "day": 1, "part": 2,
      "parse": {"status": "measured", "samples": 10,
        "min_ns": 2160, "median_ns": 2400, "mean_ns": 2400, "max_ns": 2880},
      "execute": {"status": "measured", "samples": 10,
        "min_ns": 16200, "median_ns": 18000, "mean_ns": 18000, "max_ns": 21600}
    }
  ],
  "summary": {"parts_total": 2, "parts_ok": 2, "parts_failed": 0, "status": "success"}
}"#;

    #[test]
    fn reads_and_preserves_beta_history_wire_format() {
        let directory = tempfile::tempdir().unwrap();
        let store = LocalHistoryStore::new(directory.path(), "rust").unwrap();
        let run_id = RunId::parse("20241202T080000000Z-0000000a").unwrap();
        let relative_path =
            Path::new(".aoc-toolkit/benchmarks/rust/runs/20241202T080000000Z-0000000a.json");
        let path = directory.path().join(relative_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, BETA_HISTORY).unwrap();

        let record = store.load(&run_id).unwrap();
        assert_eq!(
            serde_json::to_value(record).unwrap(),
            serde_json::from_str::<serde_json::Value>(BETA_HISTORY).unwrap()
        );
        assert_eq!(fs::read_to_string(path).unwrap(), BETA_HISTORY);
    }
}
