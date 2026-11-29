//! Port 1:1 de `apps/web/src/model/project.test.ts` y `utils/layout.test.ts`.
//! Si estos tests pasan, el editor Rust se comporta como el TS que reemplaza.

use lexomata_core::model::{LexoProject, MachineType, TransitionRule};
use lexomata_editor::labels::{grouped_label, ui_alphabet};
use lexomata_editor::layout::{layout_states, LayoutStrategy};
use lexomata_editor::normalize::normalize_json;
use lexomata_editor::ops::*;

const NOW: &str = "2026-11-28T00:00:00Z";

fn project(machine_type: MachineType, name: &str) -> LexoProject {
    create_project(machine_type, name, "project-test", NOW)
}

fn fa(symbol: Option<&str>) -> TransitionRule {
    TransitionRule::Fa {
        symbol: symbol.map(str::to_owned),
    }
}

fn ids(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

#[test]
fn crea_proyecto_con_estado_inicial_y_alfabeto() {
    let p = project(MachineType::Dfa, "Prueba");
    assert_eq!(p.name, "Prueba");
    assert_eq!(p.schema_version, "1.0.0");
    assert_eq!(p.config.alphabet, ids(&["0", "1"]));
    assert_eq!(p.states.len(), 1);
    assert_eq!(
        (p.states[0].id.as_str(), p.states[0].label.as_str()),
        ("s0", "q0")
    );
    assert!(p.states[0].is_initial && !p.states[0].is_accepting);
    assert!(p.transitions.is_empty());
}

#[test]
fn anade_estados_deterministas() {
    let mut p = project(MachineType::Dfa, EMPTY_PROJECT_NAME);
    assert_eq!(add_state(&mut p, 100.0, 120.0), "s1");
    assert_eq!(add_state(&mut p, 200.0, 240.0), "s2");
    let labels: Vec<_> = p.states.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["q0", "q1", "q2"]);
    assert!(!p.states[1].is_initial);
}

#[test]
fn transicion_usa_primer_simbolo() {
    let mut p = project(MachineType::Dfa, "x");
    add_state(&mut p, 400.0, 0.0);
    assert_eq!(add_transition(&mut p, "s0", "s1", None), "t0");
    assert_eq!(p.transitions[0].rule, fa(Some("0")));
}

#[test]
fn unico_inicial_y_alterna_aceptacion() {
    let mut p = project(MachineType::Dfa, "x");
    add_state(&mut p, 0.0, 0.0);
    add_state(&mut p, 100.0, 0.0);
    mark_initial(&mut p, "s2");
    assert_eq!(p.states.iter().filter(|s| s.is_initial).count(), 1);
    assert!(p.state("s2").is_some_and(|s| s.is_initial));
    toggle_accepting(&mut p, "s2");
    assert!(p.state("s2").is_some_and(|s| s.is_accepting));
}

#[test]
fn borrar_estado_borra_transiciones() {
    let mut p = project(MachineType::Dfa, "x");
    add_state(&mut p, 100.0, 0.0);
    add_transition(&mut p, "s0", "s1", None);
    remove_states(&mut p, &ids(&["s1"]));
    assert_eq!(p.states.len(), 1);
    assert!(p.transitions.is_empty());
}

#[test]
fn modo_estricto_conserva_transiciones() {
    let mut p = project(MachineType::NfaEpsilon, "x");
    add_state(&mut p, 100.0, 0.0);
    add_transition(&mut p, "s0", "s1", None);
    add_transition(&mut p, "s0", "s1", Some(fa(None)));
    set_fa_strict_mode(&mut p, true);
    assert_eq!(p.machine_type, MachineType::Dfa);
    assert_eq!(p.transitions.len(), 2);
    assert_eq!(p.transitions[1].rule, fa(None));
    set_fa_strict_mode(&mut p, false);
    assert_eq!(p.machine_type, MachineType::Nfa);
}

#[test]
fn alfabeto_y_etiqueta_agrupada() {
    let mut p = project(MachineType::Nfa, "x");
    add_state(&mut p, 100.0, 0.0);
    add_transition(&mut p, "s0", "s1", Some(fa(Some("b"))));
    add_transition(&mut p, "s0", "s1", Some(fa(Some("a"))));
    assert_eq!(ui_alphabet(&p), ids(&["0", "1", "a", "b"]));
    let refs: Vec<_> = p.transitions.iter().collect();
    assert_eq!(grouped_label(&p, &refs), "b, a");
}

#[test]
fn normaliza_archivos_incompletos() {
    let json = r#"{
        "machineType": "DFA",
        "states": [{ "id": "a", "label": "A", "x": 10, "y": 20, "isInitial": true }],
        "transitions": [
            { "id": "t", "from": "a", "to": "a", "rule": { "kind": "FA", "symbol": "0" } },
            { "id": "bad", "from": "a", "to": "missing", "rule": { "kind": "FA", "symbol": "1" } }
        ]
    }"#;
    let p = normalize_json(json, "fallback", NOW).expect("normalizar");
    assert!(!p.states[0].is_accepting);
    assert_eq!(p.transitions.len(), 1);
    assert_eq!(p.config.alphabet, ids(&["0", "1"]));
    assert!(p.test_cases.is_empty());

    let err = normalize_json(r#"{"machineType":"PDA"}"#, "f", NOW).expect_err("PDA");
    assert!(err.message.contains("machineType"));
    let err = normalize_json("null", "f", NOW).expect_err("null");
    assert!(err.message.contains("proyecto válido"));
}

#[test]
fn nombres_de_archivo_con_acentos() {
    let mut p = project(MachineType::Dfa, "Mi Máquina Ñ");
    assert_eq!(project_file_name(&p, "lexo"), "mi-máquina-ñ.lexo");
    p.name = "   ".into();
    assert_eq!(project_file_name(&p, "jff"), "lexomata.jff");
}

#[test]
fn invierte_reasigna_y_comenta_aristas() {
    let mut p = project(MachineType::Dfa, "Aristas");
    let s1 = add_state(&mut p, 200.0, 120.0);
    let s2 = add_state(&mut p, 320.0, 120.0);
    add_transition(&mut p, "s0", &s1, Some(fa(Some("0"))));

    invert_edge_group(&mut p, "s0", &s1);
    assert_eq!(
        (p.transitions[0].from.as_str(), p.transitions[0].to.as_str()),
        (s1.as_str(), "s0")
    );
    reassign_edge_group(&mut p, &s1, "s0", "s0", &s2);
    assert_eq!(
        (p.transitions[0].from.as_str(), p.transitions[0].to.as_str()),
        ("s0", s2.as_str())
    );
    update_edge_group_comment(&mut p, "s0", &s2, Some("camino principal"));
    assert_eq!(
        p.transitions[0].comment.as_deref(),
        Some("camino principal")
    );
    update_edge_group_comment(&mut p, "s0", &s2, Some(""));
    assert!(p.transitions[0].comment.is_none());
}

#[test]
fn invierte_solo_seleccionadas() {
    let mut p = project(MachineType::Nfa, "Selectivo");
    let s1 = add_state(&mut p, 200.0, 120.0);
    let t0 = add_transition(&mut p, "s0", &s1, Some(fa(Some("0"))));
    let t1 = add_transition(&mut p, "s0", &s1, Some(fa(Some("1"))));
    let t2 = add_transition(&mut p, "s0", &s1, Some(fa(Some("a"))));
    invert_transitions(&mut p, &[t0.clone(), t2.clone()]);
    let dir = |id: &str| {
        let t = p
            .transitions
            .iter()
            .find(|t| t.id == id)
            .expect("transición");
        (t.from.clone(), t.to.clone())
    };
    assert_eq!(dir(&t0), (s1.clone(), "s0".into()));
    assert_eq!(dir(&t1), ("s0".into(), s1.clone()));
    assert_eq!(dir(&t2), (s1.clone(), "s0".into()));
}

#[test]
fn invierte_varias_aristas_cruza_opuestas_e_ignora_lazos() {
    let mut p = project(MachineType::Dfa, "Multi");
    let s1 = add_state(&mut p, 200.0, 120.0);
    let s2 = add_state(&mut p, 400.0, 120.0);
    let a = add_transition(&mut p, "s0", &s1, Some(fa(Some("0"))));
    let b = add_transition(&mut p, &s1, "s0", Some(fa(Some("1"))));
    let c = add_transition(&mut p, &s1, &s2, Some(fa(Some("0"))));
    let lp = add_transition(&mut p, &s2, &s2, Some(fa(Some("1"))));
    assert!(invert_edge_groups(
        &mut p,
        &[
            ("s0".into(), s1.clone()),
            (s1.clone(), "s0".into()),
            (s2.clone(), s2.clone()),
        ],
    ));
    let dir = |id: &str| {
        let t = p
            .transitions
            .iter()
            .find(|t| t.id == id)
            .expect("transición");
        (t.from.clone(), t.to.clone())
    };
    assert_eq!(dir(&a), (s1.clone(), "s0".into()));
    assert_eq!(dir(&b), ("s0".into(), s1.clone()));
    assert_eq!(dir(&c), (s1.clone(), s2.clone()));
    assert_eq!(dir(&lp), (s2.clone(), s2.clone()));
    assert!(!invert_edge_groups(&mut p, &[(s2.clone(), s2.clone())]));
}

#[test]
fn simbolo_libre_mover_y_pegar() {
    let mut p = project(MachineType::Dfa, "SmartDFA");
    let s1 = add_state(&mut p, 200.0, 120.0);
    add_transition(&mut p, "s0", &s1, None);
    assert_eq!(p.transitions[0].rule, fa(Some("0")));
    add_transition(&mut p, "s0", &s1, None);
    assert_eq!(p.transitions[1].rule, fa(Some("1")));

    move_states_by_delta(&mut p, &["s0".into(), s1.clone()], 20.0, -10.0, None);
    let moved = p.state(&s1).expect("s1");
    assert_eq!((moved.x, moved.y), (220.0, 110.0));

    let (states, transitions) = (p.states.clone(), p.transitions.clone());
    let created = paste_subgraph(&mut p, &states, &transitions, 40.0, 40.0);
    assert_eq!(created.len(), 2);
    assert_eq!(p.states.len(), 4);
    assert_eq!(p.transitions.len(), 4);
}

fn chain() -> LexoProject {
    let mut p = project(MachineType::Dfa, "x");
    add_state(&mut p, 0.0, 0.0);
    add_state(&mut p, 0.0, 0.0);
    add_transition(&mut p, "s0", "s1", None);
    add_transition(&mut p, "s1", "s2", None);
    mark_initial(&mut p, "s0");
    p
}

#[test]
fn layout_jerarquico_determinista() {
    let mut first = chain();
    let mut second = chain();
    layout_states(&mut first, LayoutStrategy::Layered);
    layout_states(&mut second, LayoutStrategy::Layered);
    assert_eq!(first.states, second.states);
    let xs: Vec<f64> = first.states.iter().map(|s| s.x).collect();
    assert_eq!(xs, [160.0, 380.0, 600.0]);
}

#[test]
fn layout_circular_sin_solapes() {
    let mut p = chain();
    layout_states(&mut p, LayoutStrategy::Circular);
    let unique: std::collections::HashSet<String> = p
        .states
        .iter()
        .map(|s| format!("{},{}", s.x, s.y))
        .collect();
    assert_eq!(unique.len(), 3);
}

#[test]
fn layout_sin_estados_no_cambia() {
    let mut p = project(MachineType::Dfa, "x");
    p.states.clear();
    assert!(!layout_states(&mut p, LayoutStrategy::Layered));
}
