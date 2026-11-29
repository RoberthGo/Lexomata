//! Textos derivados del modelo tal como se muestran en la UI.

use lexomata_core::model::{LexoProject, Transition, TransitionRule};
use std::collections::BTreeSet;

/// Símbolo legible de una regla (`ε` para transiciones vacías).
pub fn rule_symbol_label(project: &LexoProject, rule: &TransitionRule) -> String {
    match rule {
        TransitionRule::Fa { .. } => rule
            .fa_symbol()
            .map(str::to_owned)
            .unwrap_or_else(|| project.config.epsilon_symbol.clone()),
        TransitionRule::Tm { operations } => operations
            .iter()
            .map(|op| format!("{} ; {}, {}", op.read, op.write, op.r#move))
            .collect::<Vec<_>>()
            .join(" | "),
    }
}

/// Aristas multicarácter a medio leer, como `ENE 2/3, 000 1/3`
/// (`None` si no hay ninguna). Misma forma que `readingLabel` de la web.
pub fn pending_reading_label(
    project: &LexoProject,
    pending: &[lexomata_core::automata::FaPendingTransition],
) -> Option<String> {
    if pending.is_empty() {
        return None;
    }
    let parts: Vec<String> = pending
        .iter()
        .map(|item| {
            let symbol = project
                .transitions
                .iter()
                .find(|t| t.id == item.transition_id)
                .and_then(|t| t.rule.fa_symbol())
                .unwrap_or_default();
            format!("{symbol} {}/{}", item.consumed, item.length)
        })
        .collect();
    Some(parts.join(", "))
}

/// Etiqueta agrupada de las reglas que comparten origen y destino.
pub fn grouped_label(project: &LexoProject, transitions: &[&Transition]) -> String {
    let separator = if project.machine_type.is_finite_automaton() {
        ", "
    } else {
        "\n"
    };
    transitions
        .iter()
        .map(|t| rule_symbol_label(project, &t.rule))
        .collect::<Vec<_>>()
        .join(separator)
}

/// Alfabeto de entrada que muestra la UI: configuración + símbolos usados.
pub fn ui_alphabet(project: &LexoProject) -> Vec<String> {
    let blank = &project.config.blank_symbol;
    let mut symbols: BTreeSet<String> = project
        .config
        .alphabet
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect();
    for t in &project.transitions {
        match &t.rule {
            TransitionRule::Fa { .. } => {
                if let Some(symbol) = t.rule.fa_symbol() {
                    symbols.insert(symbol.to_owned());
                }
            }
            TransitionRule::Tm { operations } => {
                for op in operations {
                    for symbol in [&op.read, &op.write] {
                        if symbol != blank {
                            symbols.insert(symbol.clone());
                        }
                    }
                }
            }
        }
    }
    symbols.into_iter().collect()
}

/// Alfabeto de cinta que muestra la UI (incluye siempre el blanco).
pub fn ui_tape_alphabet(project: &LexoProject) -> Vec<String> {
    let mut symbols: BTreeSet<String> = project
        .config
        .tape_alphabet
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect();
    symbols.insert(project.config.blank_symbol.clone());
    for t in &project.transitions {
        if let TransitionRule::Tm { operations } = &t.rule {
            for op in operations {
                symbols.insert(op.read.clone());
                symbols.insert(op.write.clone());
            }
        }
    }
    symbols.into_iter().collect()
}

/// Grupo de reglas dibujado como una sola arista.
#[derive(Debug, Clone)]
pub struct EdgeGroup<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub transitions: Vec<&'a Transition>,
}

impl EdgeGroup<'_> {
    pub fn curve_offset(&self) -> f64 {
        self.transitions
            .first()
            .map(|t| t.curve_offset)
            .unwrap_or(0.0)
    }
}

/// Agrupa transiciones por `(from, to)` conservando el orden de aparición.
pub fn edge_groups(project: &LexoProject) -> Vec<EdgeGroup<'_>> {
    let mut groups: Vec<EdgeGroup<'_>> = Vec::new();
    for t in &project.transitions {
        match groups.iter_mut().find(|g| g.from == t.from && g.to == t.to) {
            Some(group) => group.transitions.push(t),
            None => groups.push(EdgeGroup {
                from: &t.from,
                to: &t.to,
                transitions: vec![t],
            }),
        }
    }
    groups
}

/// `true` si la arista debe curvarse por defecto: existe `to → from` y ninguna
/// de las dos tiene curvatura manual (misma regla que `GraphCanvas` y `exporters`).
pub fn has_reverse(project: &LexoProject, from: &str, to: &str) -> bool {
    if from == to {
        return false;
    }
    let straight = |a: &str, b: &str| {
        project
            .transitions
            .iter()
            .filter(|t| t.from == a && t.to == b)
            .all(|t| t.curve_offset == 0.0)
    };
    project
        .transitions
        .iter()
        .any(|t| t.from == to && t.to == from)
        && straight(from, to)
        && straight(to, from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lexomata_core::automata::FaPendingTransition;
    use lexomata_core::examples;

    #[test]
    fn pending_reading_label_matches_web() {
        let mut project = examples::binary_ending_in_01();
        project.transitions[0].rule = TransitionRule::Fa {
            symbol: Some("ENE".to_owned()),
        };
        let pending = vec![FaPendingTransition {
            transition_id: "t0".to_owned(),
            consumed: 2,
            length: 3,
        }];

        assert_eq!(pending_reading_label(&project, &[]), None);
        assert_eq!(
            pending_reading_label(&project, &pending).as_deref(),
            Some("ENE 2/3")
        );
    }
}
