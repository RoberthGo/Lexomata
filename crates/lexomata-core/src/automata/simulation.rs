//! Simulación determinista de AFD, AFN y AFN-ε.

use crate::automata::epsilon::epsilon_closure;
use crate::error::EngineError;
use crate::model::{LexoProject, Transition};
use crate::pattern::Pattern;
use crate::validation::validate_machine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Máximo de ramas representativas que se conservan por paso.
pub const MAX_TRACE_BRANCHES: usize = 64;

/// Veredicto de una simulación de autómata finito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FaVerdict {
    Accepted,
    Rejected,
    StepLimit,
}

impl FaVerdict {
    /// `true` solo para aceptación.
    pub fn is_accepted(self) -> bool {
        self == Self::Accepted
    }
}

/// Transición de varios caracteres que una rama está recorriendo.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaPendingTransition {
    pub transition_id: String,
    /// Caracteres del patrón ya leídos (siempre `0 < consumed < length`).
    pub consumed: usize,
    /// Longitud total del patrón, en caracteres.
    pub length: usize,
}

/// Rama activa representativa de una traza AFN.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaBranchTrace {
    /// Último estado alcanzado (el origen, si la rama va a mitad de arista).
    pub state_id: String,
    /// Camino de aristas completadas desde el estado inicial.
    pub transition_ids: Vec<String>,
    /// Arista de varios caracteres a medio leer, si la hay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<FaPendingTransition>,
}

/// Snapshot de la configuración en un paso de simulación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaStepSnapshot {
    pub step_index: u32,
    pub input_index: usize,
    pub consumed_symbol: Option<String>,
    pub active_state_ids: Vec<String>,
    /// Aristas completadas en este paso (incluidas las ε de la clausura).
    pub fired_transition_ids: Vec<String>,
    /// Aristas de varios caracteres que siguen a medio leer tras este paso.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_transitions: Vec<FaPendingTransition>,
    pub active_branches: Vec<FaBranchTrace>,
    pub branches_truncated: bool,
}

/// Traza completa de una simulación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaSimulationTrace {
    pub verdict: FaVerdict,
    pub steps: Vec<FaStepSnapshot>,
    pub total_steps: u32,
    pub input_length: usize,
    pub max_steps: u32,
}

/// Resultado de un caso de ejecución por lotes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaBatchResult {
    pub input: String,
    pub verdict: FaVerdict,
    pub steps: u32,
    pub elapsed_micros: u64,
}

/// Transición no vacía con su patrón ya analizado.
struct Compiled<'a> {
    transition: &'a Transition,
    pattern: Pattern,
}

/// Reglas consumidoras de un proyecto validado, en orden de aparición.
struct Machine<'a> {
    project: &'a LexoProject,
    rules: Vec<Compiled<'a>>,
}

impl<'a> Machine<'a> {
    fn new(project: &'a LexoProject) -> Self {
        let rules = project
            .transitions
            .iter()
            .filter(|transition| project.state(&transition.to).is_some())
            .filter_map(|transition| {
                let pattern = transition.rule.fa_pattern()?.ok()?;
                Some(Compiled {
                    transition,
                    pattern,
                })
            })
            .collect();
        Self { project, rules }
    }

    fn rule(&self, transition_id: &str) -> Option<&Compiled<'a>> {
        self.rules
            .iter()
            .find(|rule| rule.transition.id == transition_id)
    }

    fn leaving<'m>(&'m self, state_id: &'m str) -> impl Iterator<Item = &'m Compiled<'a>> {
        self.rules
            .iter()
            .filter(move |rule| rule.transition.from == state_id)
    }
}

/// Configuración a mitad de una arista: `(id de transición, caracteres leídos)`.
type InFlight = (String, usize);

#[derive(Debug, Clone)]
struct BranchPath {
    state_id: String,
    transition_ids: Vec<String>,
    visited: BTreeSet<String>,
    pending: Option<InFlight>,
}

impl BranchPath {
    fn new(state_id: &str) -> Self {
        let mut visited = BTreeSet::new();
        visited.insert(state_id.to_owned());
        Self {
            state_id: state_id.to_owned(),
            transition_ids: Vec::new(),
            visited,
            pending: None,
        }
    }

    fn arrive(&self, transition: &Transition) -> Self {
        let mut next = self.clone();
        next.state_id = transition.to.clone();
        next.transition_ids.push(transition.id.clone());
        next.visited.insert(transition.to.clone());
        next.pending = None;
        next
    }
}

/// Simula una cadena sobre un autómata finito.
///
/// `max_steps` limita los símbolos consumidos; `0` usa
/// `config.default_max_steps`. Devuelve el primer error de validación si el
/// proyecto no es simulable.
///
/// Cada paso consume exactamente un carácter. Una transición cuyo patrón
/// tiene `n` caracteres (`ENE`, `2[0-3]`) se completa tras `n` pasos; en los
/// intermedios aparece en `pending_transitions` y no en `active_state_ids`.
pub fn simulate_fa(
    project: &LexoProject,
    input: &str,
    max_steps: u32,
) -> Result<FaSimulationTrace, EngineError> {
    let report = validate_machine(project);
    if let Some(error) = report.errors.first() {
        return Err(error.clone());
    }

    Ok(simulate_validated(&Machine::new(project), input, max_steps))
}

fn simulate_validated(machine: &Machine<'_>, input: &str, max_steps: u32) -> FaSimulationTrace {
    let project = machine.project;
    let max_steps = if max_steps == 0 {
        project.config.default_max_steps
    } else {
        max_steps
    };

    let symbols: Vec<char> = input.chars().collect();
    let initial_id = project
        .initial_state()
        .map(|state| state.id.clone())
        .unwrap_or_default();

    let initial_closure = epsilon_closure_of_state(project, &initial_id);
    let mut current = initial_closure.states.clone();
    let mut pending: BTreeSet<InFlight> = BTreeSet::new();

    let (mut branches, initial_truncated) = if initial_id.is_empty() {
        (Vec::new(), false)
    } else {
        expand_branch_limited(project, BranchPath::new(&initial_id), MAX_TRACE_BRANCHES)
    };

    let mut steps = vec![FaStepSnapshot {
        step_index: 0,
        input_index: 0,
        consumed_symbol: None,
        active_state_ids: current.iter().cloned().collect(),
        fired_transition_ids: initial_closure.transition_ids,
        pending_transitions: Vec::new(),
        active_branches: to_trace(machine, &branches),
        branches_truncated: initial_truncated,
    }];

    let mut verdict = None;

    for (index, symbol) in symbols.iter().copied().enumerate() {
        if index as u32 >= max_steps {
            verdict = Some(FaVerdict::StepLimit);
            break;
        }

        let mut completed = BTreeSet::new();
        let mut arrivals = BTreeSet::new();
        let mut next_pending = BTreeSet::new();

        let mut advance = |rule: &Compiled<'_>, consumed: usize| {
            if !rule.pattern.matches_at(consumed, symbol) {
                return;
            }
            if consumed + 1 == rule.pattern.len() {
                completed.insert(rule.transition.id.clone());
                arrivals.insert(rule.transition.to.clone());
            } else {
                next_pending.insert((rule.transition.id.clone(), consumed + 1));
            }
        };

        for state_id in &current {
            for rule in machine.leaving(state_id) {
                advance(rule, 0);
            }
        }
        for (transition_id, consumed) in &pending {
            if let Some(rule) = machine.rule(transition_id) {
                advance(rule, *consumed);
            }
        }

        let closure = epsilon_closure(project, &arrivals);
        current = closure.states.clone();
        pending = next_pending;

        let mut fired = completed;
        fired.extend(closure.transition_ids);

        let (next_branches, truncated) = step_branches(machine, &branches, symbol);
        branches = next_branches;

        steps.push(FaStepSnapshot {
            step_index: (index + 1) as u32,
            input_index: index + 1,
            consumed_symbol: Some(symbol.to_string()),
            active_state_ids: current.iter().cloned().collect(),
            fired_transition_ids: fired.into_iter().collect(),
            pending_transitions: pending
                .iter()
                .filter_map(|(id, consumed)| pending_of(machine, id, *consumed))
                .collect(),
            active_branches: to_trace(machine, &branches),
            branches_truncated: truncated,
        });

        if current.is_empty() && pending.is_empty() {
            verdict = Some(FaVerdict::Rejected);
            break;
        }
    }

    let verdict = verdict.unwrap_or_else(|| {
        if current.iter().any(|state_id| {
            project
                .state(state_id)
                .is_some_and(|state| state.is_accepting)
        }) {
            FaVerdict::Accepted
        } else {
            FaVerdict::Rejected
        }
    });

    let total_steps = steps.len().saturating_sub(1) as u32;

    FaSimulationTrace {
        verdict,
        steps,
        total_steps,
        input_length: symbols.len(),
        max_steps,
    }
}

fn pending_of(
    machine: &Machine<'_>,
    transition_id: &str,
    consumed: usize,
) -> Option<FaPendingTransition> {
    let rule = machine.rule(transition_id)?;
    Some(FaPendingTransition {
        transition_id: transition_id.to_owned(),
        consumed,
        length: rule.pattern.len(),
    })
}

fn epsilon_closure_of_state(
    project: &LexoProject,
    state_id: &str,
) -> crate::automata::EpsilonClosure {
    let mut seeds = BTreeSet::new();
    if !state_id.is_empty() {
        seeds.insert(state_id.to_owned());
    }
    epsilon_closure(project, &seeds)
}

fn step_branches(
    machine: &Machine<'_>,
    previous: &[BranchPath],
    symbol: char,
) -> (Vec<BranchPath>, bool) {
    let project = machine.project;
    let mut results = Vec::new();
    let mut truncated = false;

    // Avanza una rama por `rule` habiendo leído ya `consumed` caracteres.
    // Devuelve `true` si se alcanzó el límite de ramas.
    let mut push = |results: &mut Vec<BranchPath>,
                    path: &BranchPath,
                    rule: &Compiled<'_>,
                    consumed: usize|
     -> bool {
        if !rule.pattern.matches_at(consumed, symbol) {
            return false;
        }
        let remaining = MAX_TRACE_BRANCHES.saturating_sub(results.len());
        if remaining == 0 {
            return true;
        }
        if consumed + 1 < rule.pattern.len() {
            let mut next = path.clone();
            next.pending = Some((rule.transition.id.clone(), consumed + 1));
            results.push(next);
        } else {
            let (mut expanded, was_truncated) =
                expand_branch_limited(project, path.arrive(rule.transition), remaining);
            results.append(&mut expanded);
            truncated |= was_truncated;
        }
        results.len() >= MAX_TRACE_BRANCHES
    };

    for path in previous {
        let full = match &path.pending {
            Some((transition_id, consumed)) => match machine.rule(transition_id) {
                Some(rule) => push(&mut results, path, rule, *consumed),
                None => false,
            },
            None => {
                let mut full = false;
                for rule in machine.leaving(&path.state_id) {
                    if push(&mut results, path, rule, 0) {
                        full = true;
                        break;
                    }
                }
                full
            }
        };
        if full {
            return (results, true);
        }
    }

    (results, truncated)
}

fn expand_branch_limited(
    project: &LexoProject,
    branch: BranchPath,
    limit: usize,
) -> (Vec<BranchPath>, bool) {
    if limit == 0 {
        return (Vec::new(), true);
    }

    let mut result = vec![branch.clone()];
    let mut stack = vec![branch];

    while let Some(current) = stack.pop() {
        for transition in project.transitions.iter().filter(|transition| {
            transition.from == current.state_id && transition.rule.is_epsilon()
        }) {
            if project.state(&transition.to).is_none() || current.visited.contains(&transition.to) {
                continue;
            }

            if result.len() >= limit {
                return (result, true);
            }

            let next = current.arrive(transition);
            result.push(next.clone());
            stack.push(next);
        }
    }

    (result, false)
}

fn to_trace(machine: &Machine<'_>, branches: &[BranchPath]) -> Vec<FaBranchTrace> {
    branches
        .iter()
        .map(|branch| FaBranchTrace {
            state_id: branch.state_id.clone(),
            transition_ids: branch.transition_ids.clone(),
            pending: branch
                .pending
                .as_ref()
                .and_then(|(id, consumed)| pending_of(machine, id, *consumed)),
        })
        .collect()
}

/// Ejecuta varias cadenas sobre el mismo autómata.
pub fn batch_run(
    project: &LexoProject,
    inputs: &[String],
    max_steps: u32,
) -> Result<Vec<FaBatchResult>, EngineError> {
    let report = validate_machine(project);
    if let Some(error) = report.errors.first() {
        return Err(error.clone());
    }

    let machine = Machine::new(project);
    let mut results = Vec::with_capacity(inputs.len());

    for input in inputs {
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();

        let trace = simulate_validated(&machine, input, max_steps);

        #[cfg(not(target_arch = "wasm32"))]
        let elapsed_micros = started.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        #[cfg(target_arch = "wasm32")]
        let elapsed_micros = 0;

        results.push(FaBatchResult {
            input: input.clone(),
            verdict: trace.verdict,
            steps: trace.total_steps,
            elapsed_micros,
        });
    }

    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples;
    use crate::model::TransitionRule;

    fn accepted(trace: &FaSimulationTrace) -> bool {
        trace.verdict == FaVerdict::Accepted
    }

    #[test]
    fn dfa_accepts_strings_ending_in_01() {
        let project = examples::binary_ending_in_01();

        for input in ["01", "101", "001", "1101"] {
            let trace = simulate_fa(&project, input, 0).expect("simular");
            assert!(accepted(&trace), "{input} debería aceptarse");
        }

        for input in ["", "0", "10", "110", "0100"] {
            let trace = simulate_fa(&project, input, 0).expect("simular");
            assert!(!accepted(&trace), "{input} debería rechazarse");
        }
    }

    #[test]
    fn empty_string_checks_initial_acceptance() {
        let mut project = examples::binary_ending_in_01();
        project.states[0].is_accepting = true;

        let trace = simulate_fa(&project, "", 0).expect("simular");

        assert!(accepted(&trace));
        assert_eq!(trace.steps.len(), 1);
        assert_eq!(trace.total_steps, 0);
    }

    #[test]
    fn epsilon_cycle_terminates_and_accepts_empty() {
        let project = examples::epsilon_cycle();

        let trace = simulate_fa(&project, "", 0).expect("simular");
        assert!(accepted(&trace));
        assert_eq!(trace.steps[0].active_state_ids, vec!["s0", "s1"]);

        let trace = simulate_fa(&project, "aaa", 0).expect("simular");
        assert!(accepted(&trace));
        assert_eq!(trace.total_steps, 3);
    }

    #[test]
    fn nfa_keeps_multiple_branches_and_one_can_accept() {
        let project = examples::branching_nfa();

        let trace = simulate_fa(&project, "ab", 0).expect("simular");
        assert!(accepted(&trace));
        assert_eq!(trace.steps[1].active_state_ids, vec!["s1", "s2"]);
        assert_eq!(trace.steps[2].active_state_ids, vec!["s3"]);

        let branch = trace.steps[2]
            .active_branches
            .iter()
            .find(|branch| branch.state_id == "s3")
            .expect("rama aceptadora");
        assert_eq!(branch.transition_ids, vec!["t0", "t2"]);
    }

    #[test]
    fn nfa_rejects_when_all_branches_die() {
        let project = examples::branching_nfa();

        let trace = simulate_fa(&project, "a", 0).expect("simular");

        assert_eq!(trace.verdict, FaVerdict::Rejected);
    }

    #[test]
    fn dead_end_rejects_before_consuming_everything() {
        let mut project = examples::binary_ending_in_01();
        project
            .transitions
            .retain(|transition| transition.id != "t2");

        let trace = simulate_fa(&project, "00", 0).expect("simular");

        assert_eq!(trace.verdict, FaVerdict::Rejected);
        assert_eq!(trace.total_steps, 2);
        assert!(trace.steps[2].active_state_ids.is_empty());
        assert_eq!(trace.steps[2].input_index, 2);
    }

    #[test]
    fn step_limit_is_reported_with_partial_trace() {
        let project = examples::binary_ending_in_01();
        let input = "0".repeat(20);

        let trace = simulate_fa(&project, &input, 5).expect("simular");

        assert_eq!(trace.verdict, FaVerdict::StepLimit);
        assert_eq!(trace.total_steps, 5);
        assert_eq!(trace.steps.len(), 6);
        assert_eq!(trace.max_steps, 5);
    }

    #[test]
    fn simulation_is_deterministic() {
        let project = examples::branching_nfa();

        let first = simulate_fa(&project, "ab", 0).expect("simular");
        let second = simulate_fa(&project, "ab", 0).expect("simular");

        assert_eq!(first, second);
    }

    #[test]
    fn invalid_project_is_not_simulated() {
        let mut project = examples::binary_ending_in_01();
        project.states[0].is_initial = false;

        let error = simulate_fa(&project, "01", 0).expect_err("debe fallar");

        assert_eq!(error.code, crate::EngineErrorCode::NoInitialState);
    }

    #[test]
    fn batch_returns_one_result_per_input() {
        let project = examples::binary_ending_in_01();
        let inputs = vec!["01".to_owned(), "10".to_owned(), String::new()];

        let results = batch_run(&project, &inputs, 0).expect("lote");

        assert_eq!(results.len(), 3);
        assert_eq!(results[0].verdict, FaVerdict::Accepted);
        assert_eq!(results[1].verdict, FaVerdict::Rejected);
        assert_eq!(results[2].verdict, FaVerdict::Rejected);
        assert_eq!(results[0].steps, 2);
    }

    fn pattern_project(
        machine_type: crate::model::MachineType,
        rules: &[(&str, &str, &str, &str)],
        accepting: &[&str],
    ) -> LexoProject {
        let mut project = examples::binary_ending_in_01();
        project.machine_type = machine_type;
        project.config.alphabet.clear();
        for state in &mut project.states {
            state.is_accepting = accepting.contains(&state.id.as_str());
        }
        project.transitions = rules
            .iter()
            .map(|(id, from, to, symbol)| Transition {
                id: (*id).to_owned(),
                from: (*from).to_owned(),
                to: (*to).to_owned(),
                curve_offset: 0.0,
                rule: TransitionRule::Fa {
                    symbol: (!symbol.is_empty()).then(|| (*symbol).to_owned()),
                },
                comment: None,
            })
            .collect();
        project
    }

    fn verdict(project: &LexoProject, input: &str) -> FaVerdict {
        simulate_fa(project, input, 0).expect("simular").verdict
    }

    #[test]
    fn multi_character_transition_consumes_its_whole_string() {
        use crate::model::MachineType;
        let project = pattern_project(
            MachineType::Dfa,
            &[("t0", "s0", "s1", "ENE"), ("t1", "s1", "s2", "/")],
            &["s2"],
        );

        assert_eq!(verdict(&project, "ENE/"), FaVerdict::Accepted);
        assert_eq!(verdict(&project, "EN"), FaVerdict::Rejected);
        assert_eq!(verdict(&project, "ENA/"), FaVerdict::Rejected);
        assert_eq!(verdict(&project, "ENE//"), FaVerdict::Rejected);

        let trace = simulate_fa(&project, "ENE/", 0).expect("simular");
        assert_eq!(trace.total_steps, 4);
        // Tras 'E' y 'N' la arista va a medio leer: no hay estado activo.
        assert!(trace.steps[1].active_state_ids.is_empty());
        assert_eq!(
            trace.steps[2].pending_transitions,
            vec![FaPendingTransition {
                transition_id: "t0".to_owned(),
                consumed: 2,
                length: 3,
            }]
        );
        assert!(trace.steps[2].fired_transition_ids.is_empty());
        // Al leer la segunda 'E' se completa t0.
        assert_eq!(trace.steps[3].active_state_ids, vec!["s1"]);
        assert_eq!(trace.steps[3].fired_transition_ids, vec!["t0"]);
        assert!(trace.steps[3].pending_transitions.is_empty());
        let branch = &trace.steps[2].active_branches[0];
        assert_eq!(branch.state_id, "s0");
        assert_eq!(branch.pending.as_ref().map(|p| p.consumed), Some(2));
    }

    #[test]
    fn rejection_waits_for_pending_transitions() {
        use crate::model::MachineType;
        let project = pattern_project(MachineType::Dfa, &[("t0", "s0", "s1", "abc")], &["s1"]);

        let trace = simulate_fa(&project, "abx", 0).expect("simular");
        assert_eq!(trace.verdict, FaVerdict::Rejected);
        assert_eq!(trace.total_steps, 3);

        let trace = simulate_fa(&project, "x", 0).expect("simular");
        assert_eq!(trace.total_steps, 1);
    }

    #[test]
    fn character_classes_match_one_character() {
        use crate::model::MachineType;
        let project = pattern_project(
            MachineType::Dfa,
            &[
                ("t0", "s0", "s1", "[0-9]"),
                ("t1", "s1", "s2", "[AxB]"),
                ("t2", "s2", "s2", "2[0-3]"),
            ],
            &["s2"],
        );

        for input in ["0A", "9x", "5B", "5B23", "1x2021"] {
            assert_eq!(verdict(&project, input), FaVerdict::Accepted, "{input}");
        }
        for input in ["A0", "0b", "0X", "5B24", "5B2"] {
            assert_eq!(verdict(&project, input), FaVerdict::Rejected, "{input}");
        }
    }

    #[test]
    fn escaped_metacharacters_are_literal() {
        use crate::model::MachineType;
        let project = pattern_project(
            MachineType::Dfa,
            &[("t0", "s0", "s1", "\\[0\\]"), ("t1", "s1", "s2", "\\,")],
            &["s2"],
        );

        assert_eq!(verdict(&project, "[0],"), FaVerdict::Accepted);
        assert_eq!(verdict(&project, "5,"), FaVerdict::Rejected);
    }

    #[test]
    fn nfa_branches_of_different_lengths_run_in_parallel() {
        use crate::model::MachineType;
        // "ab" va directo a s2; "a" + "b" pasa por s1. Ambas aceptan "ab".
        let project = pattern_project(
            MachineType::Nfa,
            &[
                ("t0", "s0", "s2", "ab"),
                ("t1", "s0", "s1", "a"),
                ("t2", "s1", "s2", "b"),
            ],
            &["s2"],
        );

        let trace = simulate_fa(&project, "ab", 0).expect("simular");
        assert_eq!(trace.verdict, FaVerdict::Accepted);
        assert_eq!(trace.steps[1].active_state_ids, vec!["s1"]);
        assert_eq!(trace.steps[1].pending_transitions.len(), 1);
        assert_eq!(trace.steps[2].fired_transition_ids, vec!["t0", "t2"]);
        assert_eq!(trace.steps[2].active_branches.len(), 2);
    }

    #[test]
    fn multi_character_then_epsilon_closure() {
        use crate::model::MachineType;
        let project = pattern_project(
            MachineType::NfaEpsilon,
            &[("t0", "s0", "s1", "xy"), ("t1", "s1", "s2", "")],
            &["s2"],
        );

        let trace = simulate_fa(&project, "xy", 0).expect("simular");
        assert_eq!(trace.verdict, FaVerdict::Accepted);
        assert_eq!(trace.steps[2].active_state_ids, vec!["s1", "s2"]);
        assert_eq!(trace.steps[2].fired_transition_ids, vec!["t0", "t1"]);
    }

    #[test]
    fn unicode_input_is_tokenized_by_character() {
        let mut project = examples::binary_ending_in_01();
        project.config.alphabet = vec!["á".to_owned()];
        project.transitions = vec![
            crate::model::Transition {
                id: "t0".to_owned(),
                from: "s0".to_owned(),
                to: "s1".to_owned(),
                curve_offset: 0.0,
                rule: TransitionRule::Fa {
                    symbol: Some("á".to_owned()),
                },
                comment: None,
            },
            crate::model::Transition {
                id: "t1".to_owned(),
                from: "s1".to_owned(),
                to: "s2".to_owned(),
                curve_offset: 0.0,
                rule: TransitionRule::Fa {
                    symbol: Some("é".to_owned()),
                },
                comment: None,
            },
        ];

        let trace = simulate_fa(&project, "áé", 0).expect("simular unicode");

        assert!(accepted(&trace));
        assert_eq!(trace.input_length, 2);
    }
}
