//! Puente delgado entre el motor Rust y la interfaz Web/Nativa.
//!
//! Regla: ninguna función de este crate debe usar `unwrap`, `expect` ni `panic!`
//! en código de producción. Los errores se devuelven como `Result` serializable.
//!
//! Todas las funciones reciben y devuelven JSON tipado con el sobre:
//! `{ "ok": true, "data": ... }` o `{ "ok": false, "error": ... }`.

use lexomata_core::automata::{
    minimize_dfa, nfa_to_dfa_with_dead_state, simulate_fa, FaBatchResult, FaSimulationTrace,
    MinimizeResult, NfaToDfaResult,
};
use lexomata_core::error::{EngineError, EngineErrorCode};
use lexomata_core::formal::get_formal_definition as core_formal_definition;
use lexomata_core::formats::{
    export_jflap_xml as core_export_jflap, import_jflap_xml as core_import_jflap,
};
use lexomata_core::model::LexoProject;
use lexomata_core::turing::{
    rewind as core_rewind, tm_batch_run as core_tm_batch_run, tm_init as core_tm_init,
    tm_run_full as core_tm_run_full, tm_step as core_tm_step, TmBatchResult, TmFullRunResult,
    TmRuntimeState, TmStepDelta, TmStepResult, TmStepSnapshot,
};
use lexomata_core::validation::{validate_machine as core_validate_machine, ValidationReport};
use serde::de::DeserializeOwned;
use serde::Serialize;
use wasm_bindgen::prelude::*;

const INTERNAL_ERROR_JSON: &str = concat!(
    r#"{"ok":false,"error":{"code":"INTERNAL_ERROR","#,
    r#""message":"No se pudo serializar la respuesta del motor."}}"#
);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OkEnvelope<T> {
    ok: bool,
    data: T,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorEnvelope {
    ok: bool,
    error: EngineError,
}

fn success<T: Serialize>(data: T) -> String {
    serde_json::to_string(&OkEnvelope { ok: true, data })
        .unwrap_or_else(|_| INTERNAL_ERROR_JSON.to_owned())
}

fn failure(error: EngineError) -> String {
    serde_json::to_string(&ErrorEnvelope { ok: false, error })
        .unwrap_or_else(|_| INTERNAL_ERROR_JSON.to_owned())
}

fn run<T: Serialize>(operation: impl FnOnce() -> Result<T, EngineError>) -> String {
    match operation() {
        Ok(data) => success(data),
        Err(error) => failure(error),
    }
}

fn parse_project(json: &str) -> Result<LexoProject, EngineError> {
    parse_json(json, "proyecto .lexo")
}

fn parse_json<T: DeserializeOwned>(json: &str, label: &str) -> Result<T, EngineError> {
    serde_json::from_str(json).map_err(|error| {
        EngineError::new(
            EngineErrorCode::InvalidSchema,
            format!("JSON inválido para {label}: {error}"),
        )
    })
}

/// Versión del motor, útil para diagnóstico y comprobaciones de humo.
#[wasm_bindgen]
pub fn engine_version() -> String {
    lexomata_core::engine_version().to_owned()
}

/// Valida un proyecto y devuelve errores bloqueantes y advertencias.
#[wasm_bindgen]
pub fn validate_machine(project_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        Ok::<ValidationReport, EngineError>(core_validate_machine(&project))
    })
}

/// Devuelve la definición formal y la tabla de transiciones.
#[wasm_bindgen]
pub fn get_formal_definition(project_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        core_formal_definition(&project)
    })
}

/// Simula una cadena sobre un AFD, AFN o AFN-ε.
#[wasm_bindgen]
pub fn fa_simulate_full(project_json: &str, input: &str, max_steps: u32) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        simulate_fa(&project, input, max_steps)
    })
}

/// Ejecuta una lista de cadenas sobre un autómata finito.
#[wasm_bindgen]
pub fn fa_batch_run(project_json: &str, inputs_json: &str, max_steps: u32) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let inputs: Vec<String> = parse_json(inputs_json, "lista de entradas")?;
        let mut results: Vec<FaBatchResult> = Vec::with_capacity(inputs.len());

        for input in inputs {
            let trace: FaSimulationTrace = simulate_fa(&project, &input, max_steps)?;
            results.push(FaBatchResult {
                input,
                verdict: trace.verdict,
                steps: trace.total_steps,
                elapsed_micros: 0,
            });
        }

        Ok::<Vec<FaBatchResult>, EngineError>(results)
    })
}

/// Convierte un AFN o AFN-ε en un AFD por construcción de subconjuntos.
#[wasm_bindgen]
pub fn fa_nfa_to_dfa(project_json: &str, include_dead_state: bool) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let result: NfaToDfaResult = nfa_to_dfa_with_dead_state(&project, include_dead_state)?;
        Ok::<NfaToDfaResult, EngineError>(result)
    })
}

/// Minimiza un AFD por refinamiento de particiones.
#[wasm_bindgen]
pub fn fa_minimize_dfa(project_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let result: MinimizeResult = minimize_dfa(&project)?;
        Ok::<MinimizeResult, EngineError>(result)
    })
}

/// Inicializa una máquina de Turing de una cinta.
#[wasm_bindgen]
pub fn tm_init(project_json: &str, tape_inputs_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let inputs: Vec<String> = parse_json(tape_inputs_json, "entradas de cinta")?;
        let snapshot: TmStepSnapshot = core_tm_init(&project, &inputs)?;
        Ok::<TmStepSnapshot, EngineError>(snapshot)
    })
}

/// Convierte un snapshot de la interfaz en el estado de ejecución completo.
#[wasm_bindgen]
pub fn tm_runtime_from_snapshot(snapshot_json: &str) -> String {
    run(|| {
        let snapshot: TmStepSnapshot = parse_json(snapshot_json, "snapshot de ejecución")?;
        Ok::<TmRuntimeState, EngineError>(TmRuntimeState::from_snapshot(&snapshot))
    })
}

/// Ejecuta un paso interactivo de una máquina de Turing.
#[wasm_bindgen]
pub fn tm_step(project_json: &str, runtime_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let runtime: TmRuntimeState = parse_json(runtime_json, "estado de ejecución")?;
        let result: TmStepResult = core_tm_step(&project, &runtime)?;
        Ok::<TmStepResult, EngineError>(result)
    })
}

/// Ejecuta una máquina de Turing hasta detenerse o alcanzar el límite.
#[wasm_bindgen]
pub fn tm_run_full(project_json: &str, tape_inputs_json: &str, max_steps: u32) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let inputs: Vec<String> = parse_json(tape_inputs_json, "entradas de cinta")?;
        let result: TmFullRunResult = core_tm_run_full(&project, &inputs, max_steps)?;
        Ok::<TmFullRunResult, EngineError>(result)
    })
}

/// Ejecuta varios casos de cinta por lotes.
#[wasm_bindgen]
pub fn tm_batch_run(project_json: &str, cases_json: &str, max_steps: u32) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let cases: Vec<Vec<String>> = parse_json(cases_json, "casos de cinta")?;
        let results: Vec<TmBatchResult> = core_tm_batch_run(&project, &cases, max_steps)?;
        Ok::<Vec<TmBatchResult>, EngineError>(results)
    })
}

/// Deshace pasos aplicando sus deltas en orden inverso.
#[wasm_bindgen]
pub fn tm_rewind(project_json: &str, runtime_json: &str, deltas_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        let runtime: TmRuntimeState = parse_json(runtime_json, "estado de ejecución")?;
        let deltas: Vec<TmStepDelta> = parse_json(deltas_json, "deltas de ejecución")?;
        let restored: TmRuntimeState = core_rewind(&project, &runtime, &deltas);
        Ok::<TmRuntimeState, EngineError>(restored)
    })
}

/// Importa un archivo `.jff` de JFLAP.
#[wasm_bindgen]
pub fn import_jflap_xml(xml: &str) -> String {
    run(|| core_import_jflap(xml))
}

/// Exporta un proyecto a XML `.jff` compatible con JFLAP.
#[wasm_bindgen]
pub fn export_jflap_xml(project_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        core_export_jflap(&project)
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExampleEntry {
    id: &'static str,
    project: LexoProject,
}

/// Lista los ejemplos integrados, listos para cargar en la interfaz.
#[wasm_bindgen]
pub fn list_examples() -> String {
    run(|| {
        let entries = vec![
            ExampleEntry {
                id: "binary-ending-in-01",
                project: lexomata_core::examples::binary_ending_in_01(),
            },
            ExampleEntry {
                id: "epsilon-cycle",
                project: lexomata_core::examples::epsilon_cycle(),
            },
            ExampleEntry {
                id: "branching-nfa",
                project: lexomata_core::examples::branching_nfa(),
            },
            ExampleEntry {
                id: "redundant-dfa",
                project: lexomata_core::examples::redundant_dfa(),
            },
            ExampleEntry {
                id: "binary-increment-tm",
                project: lexomata_core::examples::binary_increment_tm(),
            },
            ExampleEntry {
                id: "equal-zeros-ones-tm",
                project: lexomata_core::examples::equal_zeros_ones_tm(),
            },
            ExampleEntry {
                id: "negative-tape-tm",
                project: lexomata_core::examples::negative_tape_tm(),
            },
            ExampleEntry {
                id: "infinite-loop-tm",
                project: lexomata_core::examples::infinite_loop_tm(),
            },
        ];

        Ok::<Vec<ExampleEntry>, EngineError>(entries)
    })
}

// ---------------------------------------------------------------------------
// Editor compartido (specs/11). La web usa estas funciones en lugar de la
// lógica TS de `model/project.ts`, `geometry.ts`, `layout.ts` y el historial.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EditorSnapshot<'a> {
    project: &'a LexoProject,
    outcome: Option<lexomata_editor::ActionOutcome>,
    can_undo: bool,
    can_redo: bool,
}

/// Sesión de edición con historial. Es el único objeto con estado del puente:
/// el historial debe vivir junto a las acciones para que deshacer sea idéntico
/// en web y escritorio.
#[wasm_bindgen]
pub struct EditorSession {
    inner: lexomata_editor::Editor,
}

impl EditorSession {
    fn snapshot(&self, outcome: Option<lexomata_editor::ActionOutcome>) -> EditorSnapshot<'_> {
        EditorSnapshot {
            project: self.inner.project(),
            outcome,
            can_undo: self.inner.can_undo(),
            can_redo: self.inner.can_redo(),
        }
    }

    fn respond(&self, result: Result<lexomata_editor::ActionOutcome, EngineError>) -> String {
        match result {
            Ok(outcome) => success(self.snapshot(Some(outcome))),
            Err(error) => failure(error),
        }
    }
}

#[wasm_bindgen]
impl EditorSession {
    /// Crea una sesión a partir de un proyecto `.lexo` (se normaliza con tolerancia).
    #[wasm_bindgen(constructor)]
    pub fn new(project_json: &str, fallback_id: &str, now: &str) -> Result<EditorSession, String> {
        lexomata_editor::normalize::normalize_json(project_json, fallback_id, now)
            .map(|project| EditorSession {
                inner: lexomata_editor::Editor::new(project),
            })
            .map_err(failure)
    }

    /// Estado actual: `{ project, canUndo, canRedo }`.
    pub fn snapshot_json(&self) -> String {
        success(self.snapshot(None))
    }

    /// Aplica una `Action` (JSON) con su propio punto de deshacer.
    pub fn apply(&mut self, action_json: &str, now: &str) -> String {
        let result = parse_json::<lexomata_editor::Action>(action_json, "acción")
            .and_then(|action| self.inner.apply(&action, now));
        self.respond(result)
    }

    /// Aplica agrupando con cambios recientes de la misma `key`.
    pub fn apply_coalesced(
        &mut self,
        key: &str,
        action_json: &str,
        now: &str,
        now_ms: f64,
    ) -> String {
        let result =
            parse_json::<lexomata_editor::Action>(action_json, "acción").and_then(|action| {
                self.inner
                    .apply_coalesced(key, &action, now, now_ms.max(0.0) as u64)
            });
        self.respond(result)
    }

    pub fn begin_transaction(&mut self) {
        self.inner.begin_transaction();
    }

    pub fn end_transaction(&mut self) -> String {
        self.inner.end_transaction();
        success(self.snapshot(None))
    }

    /// Reemplaza el proyecto y limpia el historial.
    pub fn reset(&mut self, project_json: &str, fallback_id: &str, now: &str) -> String {
        match lexomata_editor::normalize::normalize_json(project_json, fallback_id, now) {
            Ok(project) => {
                self.inner.reset(project);
                success(self.snapshot(None))
            }
            Err(error) => failure(error),
        }
    }
}

/// Proyecto nuevo con un estado inicial `q0`.
#[wasm_bindgen]
pub fn editor_create_project(machine_type_json: &str, name: &str, id: &str, now: &str) -> String {
    run(|| {
        let machine_type = parse_json(machine_type_json, "machineType")?;
        Ok::<LexoProject, EngineError>(lexomata_editor::ops::create_project(
            machine_type,
            name,
            id,
            now,
        ))
    })
}

/// Carga tolerante de un `.lexo` (sustituye a `normalizeProject` de TS).
#[wasm_bindgen]
pub fn editor_normalize(project_json: &str, fallback_id: &str, now: &str) -> String {
    run(|| lexomata_editor::normalize::normalize_json(project_json, fallback_id, now))
}

/// Aristas listas para dibujar (geometría, etiqueta, tamaño de etiqueta).
#[wasm_bindgen]
pub fn editor_scene_edges(project_json: &str) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        Ok::<_, EngineError>(lexomata_editor::scene::scene_edges(&project))
    })
}

/// Cámara que encaja el grafo en `width × height`.
#[wasm_bindgen]
pub fn editor_fit_camera(project_json: &str, width: f64, height: f64) -> String {
    run(|| {
        let project = parse_project(project_json)?;
        Ok::<_, EngineError>(lexomata_editor::geometry::fit_camera(
            &project.states,
            width,
            height,
        ))
    })
}

#[cfg(test)]
mod tests {

    #[test]
    fn editor_session_applies_actions_and_undoes() {
        let project = project_json(&examples::binary_ending_in_01());
        let mut session = match EditorSession::new(&project, "p", "2026-01-01T00:00:00Z") {
            Ok(session) => session,
            Err(error) => panic!("{error}"),
        };
        let states = examples::binary_ending_in_01().states.len();

        let added = parse_envelope(&session.apply(r#"{"type":"addState","x":10,"y":20}"#, "now"));
        assert_eq!(added["ok"], true);
        assert_eq!(
            added["data"]["project"]["states"].as_array().map(Vec::len),
            Some(states + 1)
        );
        assert_eq!(added["data"]["canUndo"], true);

        let undone = parse_envelope(&session.apply(r#"{"type":"undo"}"#, "now"));
        assert_eq!(
            undone["data"]["project"]["states"].as_array().map(Vec::len),
            Some(states)
        );

        let bad = parse_envelope(&session.apply(r#"{"type":"nope"}"#, "now"));
        assert_eq!(bad["ok"], false);
    }

    #[test]
    fn editor_scene_returns_edges() {
        let project = project_json(&examples::binary_ending_in_01());
        let scene = parse_envelope(&editor_scene_edges(&project));
        assert_eq!(scene["ok"], true);
        assert!(scene["data"]
            .as_array()
            .is_some_and(|edges| !edges.is_empty()));
    }
    use super::*;
    use lexomata_core::examples;

    fn project_json(project: &LexoProject) -> String {
        serde_json::to_string(project).expect("serializar proyecto")
    }

    fn parse_envelope(json: &str) -> serde_json::Value {
        serde_json::from_str(json).expect("JSON del sobre")
    }

    #[test]
    fn wasm_bridge_exposes_engine_version() {
        assert!(!engine_version().is_empty());
    }

    #[test]
    fn validate_returns_ok_envelope() {
        let json = validate_machine(&project_json(&examples::binary_ending_in_01()));
        let value = parse_envelope(&json);

        assert_eq!(value["ok"], true);
        assert_eq!(value["data"]["valid"], true);
    }

    #[test]
    fn invalid_project_returns_error_envelope() {
        let json = validate_machine("{no es json}");
        let value = parse_envelope(&json);

        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "INVALID_SCHEMA");
    }

    #[test]
    fn fa_simulation_and_batch_work() {
        let project = project_json(&examples::binary_ending_in_01());

        let single = parse_envelope(&fa_simulate_full(&project, "101", 0));
        assert_eq!(single["data"]["verdict"], "ACCEPTED");

        let batch = parse_envelope(&fa_batch_run(&project, r#"["01","10",""]"#, 0));
        assert_eq!(batch["data"][0]["verdict"], "ACCEPTED");
        assert_eq!(batch["data"][1]["verdict"], "REJECTED");
        assert_eq!(batch["data"][2]["verdict"], "REJECTED");
    }

    #[test]
    fn pattern_simulation_exposes_pending_transitions() {
        let mut source = examples::binary_ending_in_01();
        source.transitions[0].rule = lexomata_core::model::TransitionRule::Fa {
            symbol: Some("ENE".to_owned()),
        };
        source.transitions[3].rule = lexomata_core::model::TransitionRule::Fa {
            symbol: Some("[2-9]".to_owned()),
        };
        let project = project_json(&source);

        let trace = parse_envelope(&fa_simulate_full(&project, "EN", 0));
        let step = &trace["data"]["steps"][2];
        assert_eq!(step["pendingTransitions"][0]["transitionId"], "t0");
        assert_eq!(step["pendingTransitions"][0]["consumed"], 2);
        assert_eq!(step["pendingTransitions"][0]["length"], 3);
        assert_eq!(step["activeBranches"][0]["pending"]["transitionId"], "t0");

        // Sin aristas a medio leer, el campo no se serializa (contrato previo).
        let plain = parse_envelope(&fa_simulate_full(&project, "1", 0));
        assert!(plain["data"]["steps"][1]
            .get("pendingTransitions")
            .is_none());

        let accepted = parse_envelope(&fa_simulate_full(&project, "ENE7", 0));
        assert_eq!(accepted["data"]["verdict"], "ACCEPTED");
    }

    #[test]
    fn conversion_and_minimization_are_exposed() {
        let nfa = project_json(&examples::branching_nfa());
        let converted = parse_envelope(&fa_nfa_to_dfa(&nfa, false));
        assert_eq!(converted["ok"], true);
        assert!(converted["data"]["subsetMap"].is_object());

        let dfa = project_json(&examples::redundant_dfa());
        let minimized = parse_envelope(&fa_minimize_dfa(&dfa));
        assert_eq!(
            minimized["data"]["minimized"]["states"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
    }

    #[test]
    fn turing_functions_work_through_the_bridge() {
        let project = project_json(&examples::binary_increment_tm());

        let init = parse_envelope(&tm_init(&project, r#"["1"]"#));
        assert_eq!(init["data"]["status"], "RUNNING");

        let snapshot = serde_json::to_string(&init["data"]).expect("snapshot");
        let runtime = parse_envelope(&tm_runtime_from_snapshot(&snapshot));
        let runtime_json = serde_json::to_string(&runtime["data"]).expect("runtime");
        let step = parse_envelope(&tm_step(&project, &runtime_json));
        assert_eq!(step["data"]["snapshot"]["tape"]["headIndex"], 1);

        let full = parse_envelope(&tm_run_full(&project, r#"["1011"]"#, 0));
        assert_eq!(full["data"]["verdict"], "ACCEPTED");

        let batch = parse_envelope(&tm_batch_run(&project, r#"[["0"],["111"]]"#, 0));
        assert_eq!(batch["data"][0]["verdict"], "ACCEPTED");
        assert_eq!(batch["data"][1]["verdict"], "ACCEPTED");
    }

    #[test]
    fn jflap_roundtrip_works_through_the_bridge() {
        let project = project_json(&examples::binary_ending_in_01());

        let exported = parse_envelope(&export_jflap_xml(&project));
        let xml = exported["data"].as_str().expect("xml").to_owned();

        let imported = parse_envelope(&import_jflap_xml(&xml));
        assert_eq!(imported["ok"], true);
        assert_eq!(imported["data"]["machineType"], "DFA");
    }

    #[test]
    fn formal_definition_is_exposed() {
        let project = project_json(&examples::binary_ending_in_01());
        let formal = parse_envelope(&get_formal_definition(&project));

        assert_eq!(formal["ok"], true);
        assert!(formal["data"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("q0")));
    }

    #[test]
    fn builtin_examples_are_listed() {
        let listed = parse_envelope(&list_examples());

        assert_eq!(listed["ok"], true);
        assert_eq!(listed["data"].as_array().map(Vec::len), Some(8));
        assert_eq!(listed["data"][0]["id"], "binary-ending-in-01");
        assert_eq!(listed["data"][0]["project"]["machineType"], "DFA");
    }
}
