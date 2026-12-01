#![cfg(any(feature = "cli", feature = "runner"))]

use aoc_toolkit::benchmark::{
    BenchmarkOptions, BenchmarkReport, BenchmarkReportError, ExpectedBenchmark,
    ExpectedBenchmarkDay,
};
use aoc_toolkit::core::Part;
use serde_json::{Value, json};

const REPORT: &str = r#"
{
  "schema_version": 1,
  "iterations": 3,
  "warmup": 1,
  "days": [
    {
      "year": 2025,
      "day": 7,
      "outcome": {
        "status": "completed",
        "parts": [{"part": 2, "parse_ns": [4, 2, 6], "execute_ns": [18, 19, 17]}]
      }
    },
    {
      "year": 2025,
      "day": 8,
      "outcome": {
        "status": "failed",
        "part": 2,
        "kind": "panic",
        "message": "Synthetic solver failed"
      }
    }
  ]
}
"#;

#[test]
fn validates_hand_written_runner_report_against_the_expected_plan() {
    let expected = ExpectedBenchmark {
        options: BenchmarkOptions::new(3, 1).unwrap(),
        days: [7, 8]
            .into_iter()
            .map(|day| ExpectedBenchmarkDay {
                year: 2025,
                day,
                parts: vec![Part::Two],
            })
            .collect(),
    };
    let report: BenchmarkReport = serde_json::from_str(REPORT).unwrap();
    assert_eq!(report.validate(&expected), Ok(()));

    let wire_report: Value = serde_json::from_str(REPORT).unwrap();
    for (field, value, error) in [
        (
            "/schema_version",
            json!(2),
            BenchmarkReportError::UnsupportedSchema { version: 2 },
        ),
        (
            "/days/0/outcome/parts/0/parse_ns",
            json!([4, 2]),
            BenchmarkReportError::InvalidSampleCount {
                year: 2025,
                day: 7,
                part: 2,
            },
        ),
        ("/days/0/day", json!(9), BenchmarkReportError::DaysMismatch),
        (
            "/days/0/outcome/parts/0/execute_ns/0",
            json!(9_007_199_254_740_992_u64),
            BenchmarkReportError::SampleTooLarge {
                year: 2025,
                day: 7,
                part: 2,
            },
        ),
    ] {
        let mut wire_report = wire_report.clone();
        *wire_report.pointer_mut(field).unwrap() = value;
        let report: BenchmarkReport = serde_json::from_value(wire_report).unwrap();
        assert_eq!(report.validate(&expected), Err(error), "{field}");
    }

    let mut unknown_field = wire_report;
    unknown_field["days"][0]["outcome"]["parts"][0]["unknown"] = json!(true);
    let error = serde_json::from_value::<BenchmarkReport>(unknown_field).unwrap_err();
    assert!(
        error.to_string().contains("unknown field `unknown`"),
        "{error}"
    );
}
