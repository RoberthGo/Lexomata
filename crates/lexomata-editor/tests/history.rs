//! Comportamiento del historial, equivalente a `useProjectStore.ts`.

use lexomata_core::model::MachineType;
use lexomata_editor::history::HISTORY_LIMIT;
use lexomata_editor::{ops, Action, Editor};

const NOW: &str = "2026-01-01T00:00:00Z";

fn editor() -> Editor {
    Editor::new(ops::create_project(MachineType::Dfa, "h", "p", NOW))
}

fn add(editor: &mut Editor) {
    editor
        .apply(&Action::AddState { x: 0.0, y: 0.0 }, NOW)
        .expect("añadir");
}

#[test]
fn undo_redo_roundtrip() {
    let mut e = editor();
    add(&mut e);
    assert_eq!(e.project().states.len(), 2);
    e.apply(&Action::Undo, NOW).expect("undo");
    assert_eq!(e.project().states.len(), 1);
    e.apply(&Action::Redo, NOW).expect("redo");
    assert_eq!(e.project().states.len(), 2);
}

#[test]
fn no_op_actions_do_not_create_history() {
    let mut e = editor();
    e.apply(
        &Action::ToggleAccepting {
            id: "missing".into(),
        },
        NOW,
    )
    .expect("no-op");
    assert!(!e.can_undo());
}

#[test]
fn history_is_capped() {
    let mut e = editor();
    for _ in 0..HISTORY_LIMIT + 10 {
        add(&mut e);
    }
    let mut undos = 0;
    while e.can_undo() {
        e.apply(&Action::Undo, NOW).expect("undo");
        undos += 1;
    }
    assert_eq!(undos, HISTORY_LIMIT);
}

#[test]
fn drag_transaction_is_a_single_undo_step() {
    let mut e = editor();
    e.begin_transaction();
    for _ in 0..5 {
        e.apply(
            &Action::MoveStates {
                ids: vec!["s0".into()],
                dx: 10.0,
                dy: 0.0,
                snap: None,
            },
            NOW,
        )
        .expect("mover");
    }
    e.end_transaction();
    assert_eq!(e.project().states[0].x, 310.0);
    e.apply(&Action::Undo, NOW).expect("undo");
    assert_eq!(e.project().states[0].x, 260.0);
    assert!(!e.can_undo());
}

#[test]
fn typing_is_coalesced() {
    let mut e = editor();
    for (i, label) in ["a", "ab", "abc"].iter().enumerate() {
        let action = Action::UpdateState {
            id: "s0".into(),
            patch: lexomata_editor::actions::StatePatch {
                label: Some((*label).into()),
                ..Default::default()
            },
        };
        e.apply_coalesced("label:s0", &action, NOW, i as u64 * 100)
            .expect("renombrar");
    }
    assert_eq!(e.project().states[0].label, "abc");
    e.apply(&Action::Undo, NOW).expect("undo");
    assert_eq!(e.project().states[0].label, "q0");
}

#[test]
fn action_json_is_stable() {
    let json =
        r#"{"type":"reassignEdgeGroup","from":"s0","to":"s1","nextFrom":"s1","nextTo":"s2"}"#;
    let action: Action = serde_json::from_str(json).expect("acción");
    assert_eq!(action.id(), "reassign-edge-group");
    assert_eq!(serde_json::to_string(&action).expect("json"), json);
}

#[test]
fn commit_project_is_undoable() {
    use lexomata_core::model::MachineType;
    use lexomata_editor::{ops, Action, Editor};
    let base = ops::create_project(MachineType::Nfa, "A", "p1", "2024-01-01T00:00:00.000Z");
    let mut editor = Editor::new(base.clone());
    let mut derived = base.clone();
    derived.name = "B".into();
    editor.commit_project(derived, "2024-01-02T00:00:00.000Z");
    assert_eq!(editor.project().name, "B");
    assert_eq!(editor.project().updated_at, "2024-01-02T00:00:00.000Z");
    editor.apply(&Action::Undo, "x").unwrap();
    assert_eq!(editor.project().name, "A");
}
