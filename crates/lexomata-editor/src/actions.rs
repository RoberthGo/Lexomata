//! Acciones del usuario con nombre estable.
//!
//! Es la columna vertebral de la paridad: la web y egui traducen sus eventos a
//! la misma [`Action`], y los atajos, menús y textos se indexan por
//! [`Action::id`]. El JSON (`{"type":"addState","x":160,"y":240}`) es el mismo
//! que usan los guiones de `fixtures/scenarios/`.

use crate::layout::{layout_states, LayoutStrategy};
use crate::ops;
use lexomata_core::error::{EngineError, EngineErrorCode};
use lexomata_core::model::{
    LexoProject, MachineConfig, State, TestCase, Transition, TransitionRule,
};
use serde::{Deserialize, Serialize};

/// Cambios parciales de un estado (campos ausentes = sin cambio).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StatePatch {
    pub label: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub is_initial: Option<bool>,
    pub is_accepting: Option<bool>,
    /// `Some("")` borra el comentario.
    pub comment: Option<String>,
}

/// Cambios parciales de una transición.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransitionPatch {
    pub from: Option<String>,
    pub to: Option<String>,
    pub curve_offset: Option<f64>,
    pub rule: Option<TransitionRule>,
    /// `Some("")` borra el comentario.
    pub comment: Option<String>,
}

/// Arista identificada por sus extremos (todas las reglas `from → to`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EdgeRef {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    AddState {
        x: f64,
        y: f64,
    },
    AddTransition {
        from: String,
        to: String,
        #[serde(default)]
        rule: Option<TransitionRule>,
    },
    MoveStates {
        ids: Vec<String>,
        dx: f64,
        dy: f64,
        #[serde(default)]
        snap: Option<f64>,
    },
    UpdateState {
        id: String,
        patch: StatePatch,
    },
    UpdateTransition {
        id: String,
        patch: TransitionPatch,
    },
    RemoveStates {
        ids: Vec<String>,
    },
    RemoveTransitions {
        ids: Vec<String>,
    },
    InvertEdgeGroup {
        from: String,
        to: String,
    },
    InvertTransitions {
        ids: Vec<String>,
    },
    /// Invierte varias aristas seleccionadas con Ctrl+clic en el lienzo.
    InvertEdgeGroups {
        edges: Vec<EdgeRef>,
    },
    ReassignEdgeGroup {
        from: String,
        to: String,
        next_from: String,
        next_to: String,
    },
    UpdateEdgeGroupComment {
        from: String,
        to: String,
        #[serde(default)]
        comment: Option<String>,
    },
    MarkInitial {
        id: String,
    },
    ToggleInitial {
        id: String,
    },
    ToggleAccepting {
        id: String,
    },
    SetFaStrictMode {
        strict: bool,
    },
    PasteSubgraph {
        states: Vec<State>,
        transitions: Vec<Transition>,
        #[serde(default = "paste_offset")]
        offset_x: f64,
        #[serde(default = "paste_offset")]
        offset_y: f64,
    },
    AutoLayout {
        strategy: LayoutStrategy,
    },
    RenameProject {
        name: String,
    },
    SetConfig {
        config: MachineConfig,
    },
    SetTestCases {
        test_cases: Vec<TestCase>,
    },
    Undo,
    Redo,
}

fn paste_offset() -> f64 {
    40.0
}

impl Action {
    /// Identificador estable (`kebab-case`) para atajos, textos y la matriz de paridad.
    pub fn id(&self) -> &'static str {
        match self {
            Self::AddState { .. } => "add-state",
            Self::AddTransition { .. } => "add-transition",
            Self::MoveStates { .. } => "move-states",
            Self::UpdateState { .. } => "update-state",
            Self::UpdateTransition { .. } => "update-transition",
            Self::RemoveStates { .. } => "remove-states",
            Self::RemoveTransitions { .. } => "remove-transitions",
            Self::InvertEdgeGroup { .. } => "invert-edge-group",
            Self::InvertTransitions { .. } => "invert-transitions",
            Self::InvertEdgeGroups { .. } => "invert-edge-groups",
            Self::ReassignEdgeGroup { .. } => "reassign-edge-group",
            Self::UpdateEdgeGroupComment { .. } => "update-edge-group-comment",
            Self::MarkInitial { .. } => "mark-initial",
            Self::ToggleInitial { .. } => "toggle-initial",
            Self::ToggleAccepting { .. } => "toggle-accepting",
            Self::SetFaStrictMode { .. } => "set-fa-strict-mode",
            Self::PasteSubgraph { .. } => "paste-subgraph",
            Self::AutoLayout { .. } => "auto-layout",
            Self::RenameProject { .. } => "rename-project",
            Self::SetConfig { .. } => "set-config",
            Self::SetTestCases { .. } => "set-test-cases",
            Self::Undo => "undo",
            Self::Redo => "redo",
        }
    }
}

/// Resultado de aplicar una acción.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionOutcome {
    pub changed: bool,
    /// Ids de estados o transiciones creados (para seleccionarlos en la UI).
    pub created_ids: Vec<String>,
}

impl ActionOutcome {
    fn changed(changed: bool) -> Self {
        Self {
            changed,
            created_ids: Vec::new(),
        }
    }

    fn created(ids: Vec<String>) -> Self {
        Self {
            changed: !ids.is_empty(),
            created_ids: ids,
        }
    }
}

fn apply_state_patch(project: &mut LexoProject, id: &str, patch: &StatePatch) -> bool {
    if patch.is_initial == Some(true) {
        ops::mark_initial(project, id);
    }
    let Some(state) = project.states.iter_mut().find(|s| s.id == id) else {
        return false;
    };
    if let Some(label) = &patch.label {
        state.label = label.clone();
    }
    if let Some(x) = patch.x {
        state.x = x;
    }
    if let Some(y) = patch.y {
        state.y = y;
    }
    if patch.is_initial == Some(false) {
        state.is_initial = false;
    }
    if let Some(accepting) = patch.is_accepting {
        state.is_accepting = accepting;
    }
    if let Some(comment) = &patch.comment {
        state.comment = (!comment.is_empty()).then(|| comment.clone());
    }
    true
}

fn apply_transition_patch(project: &mut LexoProject, id: &str, patch: &TransitionPatch) -> bool {
    let Some(t) = project.transitions.iter_mut().find(|t| t.id == id) else {
        return false;
    };
    if let Some(from) = &patch.from {
        t.from = from.clone();
    }
    if let Some(to) = &patch.to {
        t.to = to.clone();
    }
    if let Some(offset) = patch.curve_offset {
        t.curve_offset = offset;
    }
    if let Some(rule) = &patch.rule {
        t.rule = rule.clone();
    }
    if let Some(comment) = &patch.comment {
        t.comment = (!comment.is_empty()).then(|| comment.clone());
    }
    true
}

fn require_state(project: &LexoProject, id: &str) -> Result<(), EngineError> {
    if project.state(id).is_some() {
        Ok(())
    } else {
        Err(EngineError::with_related_ids(
            EngineErrorCode::InvalidSchema,
            format!("El estado {id} no existe."),
            vec![id.to_owned()],
        ))
    }
}

/// Aplica una acción de edición sobre el proyecto (sin historial ni marca de tiempo).
///
/// `Undo`/`Redo` no son ediciones: los resuelve [`crate::Editor`].
pub fn apply_action(
    project: &mut LexoProject,
    action: &Action,
) -> Result<ActionOutcome, EngineError> {
    let outcome = match action {
        Action::AddState { x, y } => ActionOutcome::created(vec![ops::add_state(project, *x, *y)]),
        Action::AddTransition { from, to, rule } => {
            require_state(project, from)?;
            require_state(project, to)?;
            ActionOutcome::created(vec![ops::add_transition(project, from, to, rule.clone())])
        }
        Action::MoveStates { ids, dx, dy, snap } => {
            ActionOutcome::changed(ops::move_states_by_delta(project, ids, *dx, *dy, *snap))
        }
        Action::UpdateState { id, patch } => {
            ActionOutcome::changed(apply_state_patch(project, id, patch))
        }
        Action::UpdateTransition { id, patch } => {
            if let Some(from) = &patch.from {
                require_state(project, from)?;
            }
            if let Some(to) = &patch.to {
                require_state(project, to)?;
            }
            ActionOutcome::changed(apply_transition_patch(project, id, patch))
        }
        Action::RemoveStates { ids } => ActionOutcome::changed(ops::remove_states(project, ids)),
        Action::RemoveTransitions { ids } => {
            ActionOutcome::changed(ops::remove_transitions(project, ids))
        }
        Action::InvertEdgeGroup { from, to } => {
            ActionOutcome::changed(ops::invert_edge_group(project, from, to))
        }
        Action::InvertTransitions { ids } => {
            ActionOutcome::changed(ops::invert_transitions(project, ids))
        }
        Action::InvertEdgeGroups { edges } => {
            let pairs: Vec<(String, String)> = edges
                .iter()
                .map(|edge| (edge.from.clone(), edge.to.clone()))
                .collect();
            ActionOutcome::changed(ops::invert_edge_groups(project, &pairs))
        }
        Action::ReassignEdgeGroup {
            from,
            to,
            next_from,
            next_to,
        } => {
            require_state(project, next_from)?;
            require_state(project, next_to)?;
            ActionOutcome::changed(ops::reassign_edge_group(
                project, from, to, next_from, next_to,
            ))
        }
        Action::UpdateEdgeGroupComment { from, to, comment } => ActionOutcome::changed(
            ops::update_edge_group_comment(project, from, to, comment.as_deref()),
        ),
        Action::MarkInitial { id } => {
            require_state(project, id)?;
            ActionOutcome::changed(ops::mark_initial(project, id))
        }
        Action::ToggleInitial { id } => ActionOutcome::changed(ops::toggle_initial(project, id)),
        Action::ToggleAccepting { id } => {
            ActionOutcome::changed(ops::toggle_accepting(project, id))
        }
        Action::SetFaStrictMode { strict } => {
            ActionOutcome::changed(ops::set_fa_strict_mode(project, *strict))
        }
        Action::PasteSubgraph {
            states,
            transitions,
            offset_x,
            offset_y,
        } => ActionOutcome::created(ops::paste_subgraph(
            project,
            states,
            transitions,
            *offset_x,
            *offset_y,
        )),
        Action::AutoLayout { strategy } => {
            ActionOutcome::changed(layout_states(project, *strategy))
        }
        Action::RenameProject { name } => {
            let changed = project.name != *name;
            project.name = name.clone();
            ActionOutcome::changed(changed)
        }
        Action::SetConfig { config } => {
            let changed = project.config != *config;
            project.config = config.clone();
            ActionOutcome::changed(changed)
        }
        Action::SetTestCases { test_cases } => {
            let changed = project.test_cases != *test_cases;
            project.test_cases = test_cases.clone();
            ActionOutcome::changed(changed)
        }
        Action::Undo | Action::Redo => {
            return Err(EngineError::new(
                EngineErrorCode::UnsupportedOperation,
                "Deshacer/rehacer se aplican sobre el historial del editor.",
            ))
        }
    };
    Ok(outcome)
}
