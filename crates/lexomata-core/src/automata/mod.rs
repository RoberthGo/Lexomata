//! Algoritmos de autómatas finitos: clausura ε, simulación y transformaciones.

use crate::model::{LexoProject, State, Transition, TransitionRule};
use crate::pattern::{chars_to_pattern, Atom, Pattern};
use std::collections::BTreeSet;

pub mod conversion;
pub mod epsilon;
pub mod minimization;
pub mod simulation;

pub use conversion::{nfa_to_dfa, nfa_to_dfa_with_dead_state, NfaToDfaResult};
pub use epsilon::{epsilon_closure, EpsilonClosure};
pub use minimization::{merged_states, minimize_dfa, MinimizeResult};
pub use simulation::{
    batch_run, simulate_fa, FaBatchResult, FaBranchTrace, FaPendingTransition, FaSimulationTrace,
    FaStepSnapshot, FaVerdict, MAX_TRACE_BRANCHES,
};

/// Arista de un carácter ya compilada: `(origen, destino, átomo)`.
pub(crate) struct CharEdge {
    pub from: String,
    pub to: String,
    pub atom: Atom,
}

/// `true` si alguna regla FA usa algo más que un carácter literal (cadenas o
/// clases). Los resultados de las transformaciones se compactan entonces en
/// clases para que el grafo siga siendo legible.
pub(crate) fn uses_patterns(project: &LexoProject) -> bool {
    project.transitions.iter().any(|transition| {
        matches!(transition.rule.fa_pattern(), Some(Ok(pattern)) if !pattern.is_single_char())
    })
}

/// `true` si alguna regla FA consume más de un carácter.
pub(crate) fn has_multi_char_rules(project: &LexoProject) -> bool {
    project.transitions.iter().any(
        |transition| matches!(transition.rule.fa_pattern(), Some(Ok(pattern)) if pattern.len() > 1),
    )
}

/// Sufijo de los estados intermedios creados por [`expand_multi_char`].
pub(crate) const INTERMEDIATE_SEPARATOR: char = '~';

/// Sustituye cada regla de `n > 1` caracteres por una cadena de `n` reglas de
/// un carácter con `n - 1` estados intermedios (`{id}~{k}`, etiqueta
/// `{origen}·{prefijo leído}`). El lenguaje aceptado no cambia; el resultado
/// es en general un AFN.
pub(crate) fn expand_multi_char(project: &LexoProject) -> LexoProject {
    let mut expanded = project.clone();
    expanded.transitions.clear();

    for transition in &project.transitions {
        let pattern = match transition.rule.fa_pattern() {
            Some(Ok(pattern)) if pattern.len() > 1 => pattern,
            _ => {
                expanded.transitions.push(transition.clone());
                continue;
            }
        };

        let from_label = project
            .state(&transition.from)
            .map(|state| state.label.clone())
            .unwrap_or_else(|| transition.from.clone());
        let (x0, y0, x1, y1) = match (
            project.state(&transition.from),
            project.state(&transition.to),
        ) {
            (Some(a), Some(b)) => (a.x, a.y, b.x, b.y),
            _ => (0.0, 0.0, 0.0, 0.0),
        };

        let length = pattern.len();
        let mut previous = transition.from.clone();
        for index in 0..length {
            let target = if index + 1 == length {
                transition.to.clone()
            } else {
                let id = format!("{}{INTERMEDIATE_SEPARATOR}{}", transition.id, index + 1);
                let t = (index + 1) as f64 / length as f64;
                expanded.states.push(State {
                    id: id.clone(),
                    label: format!("{from_label}·{}", pattern.prefix_source(index + 1)),
                    x: x0 + (x1 - x0) * t,
                    y: y0 + (y1 - y0) * t,
                    is_initial: false,
                    is_accepting: false,
                    comment: None,
                });
                id
            };
            expanded.transitions.push(Transition {
                id: format!("{}{INTERMEDIATE_SEPARATOR}t{index}", transition.id),
                from: previous,
                to: target.clone(),
                curve_offset: 0.0,
                rule: TransitionRule::Fa {
                    symbol: Some(single_atom_source(&pattern, index)),
                },
                comment: None,
            });
            previous = target;
        }
    }

    expanded
}

/// Texto de un átomo como patrón independiente (un literal suelto no
/// necesita escape porque un patrón de un carácter siempre es literal).
fn single_atom_source(pattern: &Pattern, index: usize) -> String {
    match pattern.atoms().get(index) {
        Some(Atom::Char(c)) => c.to_string(),
        _ => pattern.atom_source(index).to_owned(),
    }
}

/// Reglas de un carácter (literal o clase) de un proyecto sin reglas
/// multicarácter. Las reglas ε o inválidas se ignoran.
pub(crate) fn char_edges(project: &LexoProject) -> Vec<CharEdge> {
    project
        .transitions
        .iter()
        .filter(|transition| project.state(&transition.to).is_some())
        .filter_map(|transition| {
            let pattern = transition.rule.fa_pattern()?.ok()?;
            let [atom] = pattern.atoms() else {
                return None;
            };
            Some(CharEdge {
                from: transition.from.clone(),
                to: transition.to.clone(),
                atom: atom.clone(),
            })
        })
        .collect()
}

/// Funde las reglas de un carácter que comparten origen y destino en una sola
/// regla con clase (`0`…`9` → `[0-9]`). Conserva el orden de primera
/// aparición y renumera los IDs con `prefix`.
pub(crate) fn compress_transitions(transitions: Vec<Transition>, prefix: &str) -> Vec<Transition> {
    let mut groups: Vec<(String, String, BTreeSet<char>)> = Vec::new();
    for transition in transitions {
        let mut chars = transition.rule.fa_symbol().unwrap_or_default().chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            continue;
        };
        match groups
            .iter_mut()
            .find(|(from, to, _)| *from == transition.from && *to == transition.to)
        {
            Some((_, _, set)) => {
                set.insert(c);
            }
            None => groups.push((transition.from, transition.to, BTreeSet::from([c]))),
        }
    }

    groups
        .into_iter()
        .enumerate()
        .map(|(index, (from, to, set))| Transition {
            id: format!("{prefix}{index}"),
            from,
            to,
            curve_offset: 0.0,
            rule: TransitionRule::Fa {
                symbol: Some(chars_to_pattern(&set)),
            },
            comment: None,
        })
        .collect()
}

/// Posición de cuadrícula determinista para estados generados.
pub(crate) fn grid_position(index: usize) -> (f64, f64) {
    const COLUMNS: usize = 4;
    const X_START: f64 = 160.0;
    const Y_START: f64 = 160.0;
    const X_STEP: f64 = 220.0;
    const Y_STEP: f64 = 180.0;

    let column = index % COLUMNS;
    let row = index / COLUMNS;

    (
        X_START + column as f64 * X_STEP,
        Y_START + row as f64 * Y_STEP,
    )
}
