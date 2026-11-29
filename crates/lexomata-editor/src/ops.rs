//! Operaciones puras de edición. Port 1:1 de `apps/web/src/model/project.ts`.
//!
//! Cada función devuelve `true` si modificó el proyecto. No tocan `updatedAt`:
//! eso lo hace [`crate::editor::Editor`] con la marca de tiempo del llamador.

use lexomata_core::model::{
    LexoProject, MachineConfig, MachineType, State, TapeMove, TmOperation, Transition,
    TransitionRule, Viewport, SCHEMA_VERSION,
};
use std::collections::{HashMap, HashSet};

/// Nombre por defecto de un proyecto nuevo.
pub const EMPTY_PROJECT_NAME: &str = "Proyecto sin título";

/// Proyecto vacío con un único estado inicial `q0`.
pub fn create_project(machine_type: MachineType, name: &str, id: &str, now: &str) -> LexoProject {
    let defaults = MachineConfig::default();
    let config = if machine_type.is_turing() {
        MachineConfig {
            alphabet: vec!["0".into(), "1".into()],
            tape_alphabet: vec!["0".into(), "1".into(), defaults.blank_symbol.clone()],
            ..defaults
        }
    } else {
        MachineConfig {
            alphabet: vec!["0".into(), "1".into()],
            ..defaults
        }
    };

    LexoProject {
        schema_version: SCHEMA_VERSION.to_owned(),
        id: id.to_owned(),
        name: name.to_owned(),
        description: None,
        machine_type,
        created_at: now.to_owned(),
        updated_at: now.to_owned(),
        config,
        states: vec![State {
            id: "s0".into(),
            label: "q0".into(),
            x: 260.0,
            y: 260.0,
            is_initial: true,
            is_accepting: false,
            comment: None,
        }],
        transitions: Vec::new(),
        test_cases: Vec::new(),
        viewport: Viewport::default(),
    }
}

fn next_free(prefix: &str, used: HashSet<&str>) -> String {
    let mut index = 0usize;
    loop {
        let candidate = format!("{prefix}{index}");
        if !used.contains(candidate.as_str()) {
            return candidate;
        }
        index += 1;
    }
}

/// Primera etiqueta `qN` libre.
pub fn next_state_label(project: &LexoProject) -> String {
    next_free(
        "q",
        project.states.iter().map(|s| s.label.as_str()).collect(),
    )
}

/// Primer id `sN` libre.
pub fn next_state_id(project: &LexoProject) -> String {
    next_free("s", project.states.iter().map(|s| s.id.as_str()).collect())
}

/// Primer id `tN` libre.
pub fn next_transition_id(project: &LexoProject) -> String {
    next_free(
        "t",
        project.transitions.iter().map(|t| t.id.as_str()).collect(),
    )
}

/// Añade un estado en `(x, y)` y devuelve su id.
pub fn add_state(project: &mut LexoProject, x: f64, y: f64) -> String {
    let state = State {
        id: next_state_id(project),
        label: next_state_label(project),
        x,
        y,
        is_initial: project.states.is_empty(),
        is_accepting: false,
        comment: None,
    };
    let id = state.id.clone();
    project.states.push(state);
    id
}

/// Regla por defecto para una transición nueva.
pub fn default_rule_for(project: &LexoProject, symbol: Option<&str>) -> TransitionRule {
    if project.machine_type.is_turing() {
        let read = symbol.unwrap_or(&project.config.blank_symbol).to_owned();
        return TransitionRule::Tm {
            operations: vec![TmOperation {
                write: read.clone(),
                read,
                r#move: TapeMove::R,
            }],
        };
    }
    TransitionRule::Fa {
        symbol: symbol.map(str::to_owned),
    }
}

fn next_free_fa_symbol(project: &LexoProject, from: &str) -> Option<String> {
    let candidates: Vec<&String> = project
        .config
        .alphabet
        .iter()
        .filter(|s| !s.is_empty())
        .collect();
    let first = (*candidates.first()?).clone();
    if project.machine_type != MachineType::Dfa {
        return Some(first);
    }
    let used: HashSet<&str> = project
        .transitions
        .iter()
        .filter(|t| t.from == from)
        .filter_map(|t| match &t.rule {
            TransitionRule::Fa {
                symbol: Some(symbol),
            } => Some(symbol.as_str()),
            _ => None,
        })
        .collect();
    Some(
        candidates
            .into_iter()
            .find(|symbol| !used.contains(symbol.as_str()))
            .cloned()
            .unwrap_or(first),
    )
}

/// Añade una transición `from → to`. Sin `rule`, elige el siguiente símbolo libre.
pub fn add_transition(
    project: &mut LexoProject,
    from: &str,
    to: &str,
    rule: Option<TransitionRule>,
) -> String {
    let rule = rule.unwrap_or_else(|| {
        let symbol = next_free_fa_symbol(project, from);
        default_rule_for(project, symbol.as_deref())
    });
    let transition = Transition {
        id: next_transition_id(project),
        from: from.to_owned(),
        to: to.to_owned(),
        curve_offset: 0.0,
        rule,
        comment: None,
    };
    let id = transition.id.clone();
    project.transitions.push(transition);
    id
}

/// Redondeo idéntico a `Math.round` de JavaScript (mitades hacia +∞).
pub fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Desplaza estados. Con `snap`, ajusta a la rejilla; si no, redondea a enteros.
pub fn move_states_by_delta(
    project: &mut LexoProject,
    ids: &[String],
    dx: f64,
    dy: f64,
    snap: Option<f64>,
) -> bool {
    if ids.is_empty() || (dx == 0.0 && dy == 0.0) {
        return false;
    }
    let targets: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let fix = |value: f64| match snap {
        Some(grid) => crate::geometry::snap_to_grid(value, grid),
        None => js_round(value),
    };
    for state in project
        .states
        .iter_mut()
        .filter(|s| targets.contains(s.id.as_str()))
    {
        state.x = fix(state.x + dx);
        state.y = fix(state.y + dy);
    }
    true
}

/// Pega una copia de estados y transiciones con desplazamiento. Devuelve los ids nuevos.
pub fn paste_subgraph(
    project: &mut LexoProject,
    states: &[State],
    transitions: &[Transition],
    offset_x: f64,
    offset_y: f64,
) -> Vec<String> {
    let mut id_map: HashMap<&str, String> = HashMap::new();
    let mut created = Vec::with_capacity(states.len());
    for source in states {
        let id = add_state(
            project,
            js_round(source.x + offset_x),
            js_round(source.y + offset_y),
        );
        if let Some(state) = project.states.iter_mut().find(|s| s.id == id) {
            state.is_accepting = source.is_accepting;
            state.comment = source.comment.clone();
        }
        id_map.insert(source.id.as_str(), id.clone());
        created.push(id);
    }
    for source in transitions {
        let (Some(from), Some(to)) = (
            id_map.get(source.from.as_str()),
            id_map.get(source.to.as_str()),
        ) else {
            continue;
        };
        let (from, to) = (from.clone(), to.clone());
        let id = add_transition(project, &from, &to, Some(source.rule.clone()));
        if let Some(transition) = project.transitions.iter_mut().find(|t| t.id == id) {
            transition.curve_offset = source.curve_offset;
            transition.comment = source.comment.clone();
        }
    }
    created
}

/// Elimina estados y sus transiciones incidentes.
pub fn remove_states(project: &mut LexoProject, ids: &[String]) -> bool {
    if ids.is_empty() {
        return false;
    }
    let removed: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let before = (project.states.len(), project.transitions.len());
    project.states.retain(|s| !removed.contains(s.id.as_str()));
    project
        .transitions
        .retain(|t| !removed.contains(t.from.as_str()) && !removed.contains(t.to.as_str()));
    before != (project.states.len(), project.transitions.len())
}

/// Elimina transiciones por id.
pub fn remove_transitions(project: &mut LexoProject, ids: &[String]) -> bool {
    if ids.is_empty() {
        return false;
    }
    let removed: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let before = project.transitions.len();
    project
        .transitions
        .retain(|t| !removed.contains(t.id.as_str()));
    before != project.transitions.len()
}

fn map_edge_group(
    project: &mut LexoProject,
    from: &str,
    to: &str,
    mut transform: impl FnMut(&mut Transition),
) -> bool {
    let mut changed = false;
    for transition in project
        .transitions
        .iter_mut()
        .filter(|t| t.from == from && t.to == to)
    {
        transform(transition);
        changed = true;
    }
    changed
}

/// Invierte todas las reglas de la arista `from → to`.
pub fn invert_edge_group(project: &mut LexoProject, from: &str, to: &str) -> bool {
    if from == to {
        return false;
    }
    map_edge_group(project, from, to, |t| {
        std::mem::swap(&mut t.from, &mut t.to)
    })
}

/// Invierte transiciones individuales (los lazos se ignoran).
pub fn invert_transitions(project: &mut LexoProject, ids: &[String]) -> bool {
    let targets: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut changed = false;
    for transition in project
        .transitions
        .iter_mut()
        .filter(|t| targets.contains(t.id.as_str()) && t.from != t.to)
    {
        std::mem::swap(&mut transition.from, &mut transition.to);
        changed = true;
    }
    changed
}

/// Invierte varias aristas a la vez (`edges` son pares `(from, to)`).
///
/// El intercambio es simultáneo: si se eligen `a → b` y `b → a`, ambas se
/// cruzan. Los lazos se ignoran. Devuelve `true` si alguna regla cambió.
pub fn invert_edge_groups(project: &mut LexoProject, edges: &[(String, String)]) -> bool {
    let targets: HashSet<(&str, &str)> = edges
        .iter()
        .filter(|(from, to)| from != to)
        .map(|(from, to)| (from.as_str(), to.as_str()))
        .collect();
    if targets.is_empty() {
        return false;
    }
    let mut changed = false;
    for transition in project.transitions.iter_mut() {
        if targets.contains(&(transition.from.as_str(), transition.to.as_str())) {
            std::mem::swap(&mut transition.from, &mut transition.to);
            changed = true;
        }
    }
    changed
}

/// Reubica todas las reglas de `from → to` a `next_from → next_to`.
pub fn reassign_edge_group(
    project: &mut LexoProject,
    from: &str,
    to: &str,
    next_from: &str,
    next_to: &str,
) -> bool {
    if from == next_from && to == next_to {
        return false;
    }
    map_edge_group(project, from, to, |t| {
        t.from = next_from.to_owned();
        t.to = next_to.to_owned();
    })
}

/// Cambia el comentario de todas las reglas de una arista (vacío = sin comentario).
pub fn update_edge_group_comment(
    project: &mut LexoProject,
    from: &str,
    to: &str,
    comment: Option<&str>,
) -> bool {
    let comment = comment.filter(|c| !c.is_empty()).map(str::to_owned);
    map_edge_group(project, from, to, |t| t.comment = comment.clone())
}

/// Marca `id` como único estado inicial.
pub fn mark_initial(project: &mut LexoProject, id: &str) -> bool {
    for state in &mut project.states {
        state.is_initial = state.id == id;
    }
    true
}

/// Alterna aceptación.
pub fn toggle_accepting(project: &mut LexoProject, id: &str) -> bool {
    match project.states.iter_mut().find(|s| s.id == id) {
        Some(state) => {
            state.is_accepting = !state.is_accepting;
            true
        }
        None => false,
    }
}

/// Alterna inicial: si ya lo es, lo desmarca; si no, lo vuelve el único inicial.
pub fn toggle_initial(project: &mut LexoProject, id: &str) -> bool {
    let Some(state) = project.states.iter_mut().find(|s| s.id == id) else {
        return false;
    };
    if state.is_initial {
        state.is_initial = false;
        return true;
    }
    mark_initial(project, id)
}

/// Alterna entre AFD estricto y AFN flexible sin tocar transiciones.
pub fn set_fa_strict_mode(project: &mut LexoProject, strict: bool) -> bool {
    if !project.machine_type.is_finite_automaton() {
        return false;
    }
    let next = if strict {
        MachineType::Dfa
    } else {
        MachineType::Nfa
    };
    if project.machine_type == next {
        return false;
    }
    project.machine_type = next;
    true
}

/// Nombre de archivo sugerido a partir del nombre del proyecto.
pub fn project_file_name(project: &LexoProject, extension: &str) -> String {
    let lowered = project.name.trim().to_lowercase();
    let mut base = String::with_capacity(lowered.len());
    let mut pending_dash = false;
    for ch in lowered.chars() {
        if ch.is_alphanumeric() {
            if pending_dash && !base.is_empty() {
                base.push('-');
            }
            pending_dash = false;
            base.push(ch);
        } else {
            pending_dash = true;
        }
    }
    if base.is_empty() {
        base.push_str("lexomata");
    }
    format!("{base}.{extension}")
}
