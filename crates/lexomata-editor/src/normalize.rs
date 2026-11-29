//! Carga tolerante de proyectos `.lexo`. Port de `normalizeProject` (TS).
//!
//! A diferencia de `serde`, que rechaza archivos incompletos, esta función
//! rellena valores por defecto y descarta reglas inválidas, igual que la web.

use crate::ops::EMPTY_PROJECT_NAME;
use lexomata_core::error::{EngineError, EngineErrorCode};
use lexomata_core::model::{
    ExpectedVerdict, LexoProject, MachineConfig, MachineType, State, TapeMove, TestCase,
    TmOperation, Transition, TransitionRule, Viewport, SCHEMA_VERSION,
};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Normaliza desde texto JSON.
pub fn normalize_json(
    json: &str,
    fallback_id: &str,
    now: &str,
) -> Result<LexoProject, EngineError> {
    let value: Value = serde_json::from_str(json).map_err(|error| {
        EngineError::new(
            EngineErrorCode::InvalidSchema,
            format!("JSON inválido: {error}"),
        )
    })?;
    normalize_project(&value, fallback_id, now)
}

fn obj(value: Option<&Value>) -> Map<String, Value> {
    value
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

fn string(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn non_empty(map: &Map<String, Value>, key: &str) -> Option<String> {
    string(map, key).filter(|s| !s.is_empty())
}

fn finite(map: &Map<String, Value>, key: &str) -> Option<f64> {
    map.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
}

fn string_list(map: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    map.get(key).and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// Reconstruye un proyecto importado o guardado, tolerando campos ausentes.
pub fn normalize_project(
    raw: &Value,
    fallback_id: &str,
    now: &str,
) -> Result<LexoProject, EngineError> {
    let candidate = raw.as_object().ok_or_else(|| {
        EngineError::new(
            EngineErrorCode::InvalidSchema,
            "El archivo no contiene un proyecto válido.",
        )
    })?;
    let machine_type: MachineType = candidate
        .get("machineType")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or_else(|| {
            EngineError::new(
                EngineErrorCode::InvalidSchema,
                "machineType ausente o no soportado.",
            )
        })?;

    let states: Vec<State> = candidate
        .get("states")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .map(|(i, v)| normalize_state(v, i))
                .collect()
        })
        .unwrap_or_default();
    let ids: HashSet<&str> = states.iter().map(|s| s.id.as_str()).collect();
    let transitions: Vec<Transition> = candidate
        .get("transitions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .enumerate()
                .filter_map(|(i, v)| normalize_transition(v, i, machine_type))
                .filter(|t| ids.contains(t.from.as_str()) && ids.contains(t.to.as_str()))
                .collect()
        })
        .unwrap_or_default();

    let created_at = string(candidate, "createdAt").unwrap_or_else(|| now.to_owned());
    Ok(LexoProject {
        schema_version: string(candidate, "schemaVersion").unwrap_or_else(|| SCHEMA_VERSION.into()),
        id: string(candidate, "id").unwrap_or_else(|| fallback_id.to_owned()),
        name: string(candidate, "name")
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| EMPTY_PROJECT_NAME.to_owned()),
        description: string(candidate, "description"),
        machine_type,
        updated_at: string(candidate, "updatedAt").unwrap_or_else(|| created_at.clone()),
        created_at,
        config: normalize_config(candidate.get("config"), machine_type),
        states,
        transitions,
        test_cases: candidate
            .get("testCases")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| normalize_test_case(v, i))
                    .collect()
            })
            .unwrap_or_default(),
        viewport: normalize_viewport(candidate.get("viewport")),
    })
}

fn normalize_state(raw: &Value, index: usize) -> State {
    let map = obj(Some(raw));
    State {
        id: string(&map, "id").unwrap_or_else(|| format!("s{index}")),
        label: non_empty(&map, "label").unwrap_or_else(|| format!("q{index}")),
        x: finite(&map, "x").unwrap_or(160.0 + (index % 4) as f64 * 220.0),
        y: finite(&map, "y").unwrap_or(160.0 + (index / 4) as f64 * 180.0),
        is_initial: map.get("isInitial").and_then(Value::as_bool) == Some(true),
        is_accepting: map.get("isAccepting").and_then(Value::as_bool) == Some(true),
        comment: string(&map, "comment"),
    }
}

fn normalize_transition(
    raw: &Value,
    index: usize,
    machine_type: MachineType,
) -> Option<Transition> {
    let map = raw.as_object()?;
    Some(Transition {
        id: string(map, "id").unwrap_or_else(|| format!("t{index}")),
        from: string(map, "from")?,
        to: string(map, "to")?,
        curve_offset: finite(map, "curveOffset").unwrap_or(0.0),
        rule: normalize_rule(map.get("rule")?, machine_type)?,
        comment: string(map, "comment"),
    })
}

fn normalize_rule(raw: &Value, machine_type: MachineType) -> Option<TransitionRule> {
    let map = raw.as_object()?;
    let kind = map.get("kind").and_then(Value::as_str);
    if machine_type.is_turing() {
        if kind != Some("TM") {
            return None;
        }
        let operations: Vec<TmOperation> = map
            .get("operations")?
            .as_array()?
            .iter()
            .filter_map(normalize_operation)
            .collect();
        return (!operations.is_empty()).then_some(TransitionRule::Tm { operations });
    }
    if kind != Some("FA") {
        return None;
    }
    Some(TransitionRule::Fa {
        symbol: non_empty(map, "symbol"),
    })
}

fn normalize_operation(raw: &Value) -> Option<TmOperation> {
    let map = raw.as_object()?;
    let r#move = match map.get("move").and_then(Value::as_str) {
        Some("L") => TapeMove::L,
        Some("R") => TapeMove::R,
        _ => TapeMove::S,
    };
    Some(TmOperation {
        read: string(map, "read")?,
        write: string(map, "write")?,
        r#move,
    })
}

fn normalize_config(raw: Option<&Value>, machine_type: MachineType) -> MachineConfig {
    let map = obj(raw);
    let defaults = MachineConfig::default();
    let base_tape = if machine_type.is_turing() {
        vec!["0".into(), "1".into(), "□".into()]
    } else {
        Vec::new()
    };
    MachineConfig {
        alphabet: string_list(&map, "alphabet").unwrap_or_else(|| vec!["0".into(), "1".into()]),
        tape_alphabet: string_list(&map, "tapeAlphabet").unwrap_or(base_tape),
        blank_symbol: non_empty(&map, "blankSymbol").unwrap_or(defaults.blank_symbol),
        epsilon_symbol: non_empty(&map, "epsilonSymbol").unwrap_or(defaults.epsilon_symbol),
        tape_count: 1,
        default_max_steps: map
            .get("defaultMaxSteps")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| v.floor().min(u32::MAX as f64) as u32)
            .unwrap_or(defaults.default_max_steps),
    }
}

fn normalize_test_case(raw: &Value, index: usize) -> Option<TestCase> {
    let map = raw.as_object()?;
    Some(TestCase {
        id: string(map, "id").unwrap_or_else(|| format!("tc{index}")),
        input: string(map, "input")?,
        expected: if map.get("expected").and_then(Value::as_str) == Some("ACCEPT") {
            ExpectedVerdict::Accept
        } else {
            ExpectedVerdict::Reject
        },
    })
}

fn normalize_viewport(raw: Option<&Value>) -> Viewport {
    let map = obj(raw);
    Viewport {
        x: finite(&map, "x").unwrap_or(0.0),
        y: finite(&map, "y").unwrap_or(0.0),
        zoom: finite(&map, "zoom").filter(|z| *z > 0.0).unwrap_or(1.0),
    }
}
