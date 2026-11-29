//! Ejecuta `fixtures/scenarios/*.json` y compara con `fixtures/golden/*.lexo`.
//!
//! La web corre exactamente los mismos archivos (ver specs/11 §6), así que un
//! cambio de comportamiento en cualquier frontend rompe este test o el suyo.

use lexomata_core::automata::simulate_fa;
use lexomata_core::model::MachineType;
use lexomata_editor::{ops, Action, Editor};
use serde::Deserialize;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-01-01T00:00:00Z";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
    machine_type: MachineType,
    name: String,
}

#[derive(Deserialize)]
struct Expectation {
    input: String,
    verdict: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Scenario {
    id: String,
    #[allow(dead_code)]
    features: Vec<String>,
    start: Start,
    actions: Vec<Action>,
    #[serde(default)]
    expect_simulation: Vec<Expectation>,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

#[test]
fn scenarios_match_golden_projects() {
    let bless = std::env::var_os("LEXOMATA_BLESS").is_some();
    let mut paths: Vec<_> = std::fs::read_dir(fixtures().join("scenarios"))
        .expect("carpeta de escenarios")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no hay escenarios");

    for path in paths {
        let text = std::fs::read_to_string(&path).expect("leer escenario");
        let scenario: Scenario =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let start = ops::create_project(
            scenario.start.machine_type,
            &scenario.start.name,
            "project-fixture",
            NOW,
        );
        let mut editor = Editor::new(start);
        for (index, action) in scenario.actions.iter().enumerate() {
            editor.apply(action, NOW).unwrap_or_else(|e| {
                panic!("{} acción #{index} ({}): {e}", scenario.id, action.id())
            });
        }

        let actual = serde_json::to_string_pretty(editor.project()).expect("serializar") + "\n";
        let golden = fixtures()
            .join("golden")
            .join(format!("{}.lexo", scenario.id));
        if bless {
            std::fs::write(&golden, &actual).expect("escribir golden");
        } else {
            let expected = std::fs::read_to_string(&golden).unwrap_or_else(|_| {
                panic!("falta {}; ejecuta con LEXOMATA_BLESS=1", golden.display())
            });
            assert_eq!(
                actual.replace("\r\n", "\n"),
                expected.replace("\r\n", "\n"),
                "escenario {}",
                scenario.id
            );
        }

        for case in &scenario.expect_simulation {
            let trace = simulate_fa(editor.project(), &case.input, 0).expect("simular");
            let verdict = serde_json::to_value(trace.verdict).expect("veredicto");
            assert_eq!(
                verdict,
                case.verdict.as_str(),
                "{} con entrada {:?}",
                scenario.id,
                case.input
            );
        }
    }
}
