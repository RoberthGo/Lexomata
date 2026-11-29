//! Reproductor de simulación. El cálculo lo hace `lexomata-core`; aquí solo se
//! guarda la traza y el paso visible.
//!
//! TODO(8.1): mover el reproductor (avance, invalidación) a
//! `lexomata-editor::player` para compartirlo con `useFaSimulation.ts`.
//! Velocidades y límites ya vienen de design/ui.toml (`SIMULATION` en la web).

use lexomata_core::automata::{simulate_fa, FaSimulationTrace};
use lexomata_core::model::LexoProject;
use lexomata_core::turing::{tm_init, tm_step, TmRuntimeState, TmStatus, TmStepSnapshot};
use std::collections::HashSet;

use lexomata_design::ui::{SIM_DEFAULT_MS, SIM_MAX_MS, SIM_MIN_MS};
const TM_INTERACTIVE_LIMIT: usize = 5_000;

pub enum Trace {
    Fa(FaSimulationTrace),
    Tm {
        snapshots: Vec<TmStepSnapshot>,
        fired: Vec<Option<String>>,
    },
}

/// Estado visible en la pastilla de veredicto (`VerdictPill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Running,
    Accepted,
    Rejected,
    StepLimit,
}

pub struct Simulation {
    pub input: String,
    pub trace: Option<Trace>,
    pub step: usize,
    pub playing: bool,
    /// Milisegundos por paso.
    pub speed_ms: u64,
    pub error: Option<String>,
    pub last_tick_ms: u64,
    /// `updatedAt` del proyecto simulado: si cambia, la traza se invalida.
    signature: String,
}

impl Default for Simulation {
    fn default() -> Self {
        Self {
            input: String::new(),
            trace: None,
            step: 0,
            playing: false,
            speed_ms: SIM_DEFAULT_MS,
            error: None,
            last_tick_ms: 0,
            signature: String::new(),
        }
    }
}

impl Simulation {
    pub fn set_speed(&mut self, ms: u64) {
        self.speed_ms = ms.clamp(SIM_MIN_MS, SIM_MAX_MS);
    }

    /// Paso adelante; sin traza, la calcula primero (como `stepForward` en la web).
    pub fn step_forward(&mut self, project: &LexoProject) {
        if self.trace.is_none() {
            self.run(project);
        } else {
            self.forward();
        }
    }

    /// Reproducir / pausar; sin traza, la calcula y arranca desde el inicio.
    pub fn toggle_play(&mut self, project: &LexoProject, now_ms: u64) {
        if self.trace.is_none() {
            self.run(project);
        } else if self.step + 1 >= self.len() && !self.playing {
            self.step = 0;
        }
        self.playing = !self.playing && self.trace.is_some();
        self.last_tick_ms = now_ms;
    }

    /// La cinta de una MT se prepara al escribir la entrada (como `useTuringSimulation`):
    /// queda en el paso 0, con el estado inicial y la entrada visibles.
    pub fn input_changed(&mut self, project: &LexoProject) {
        self.reset();
        if project.machine_type.is_turing() {
            self.run(project);
        }
    }

    /// Ejecutar rápido: traza completa y salto al final.
    pub fn fast_run(&mut self, project: &LexoProject) {
        self.run(project);
        self.step = self.len().saturating_sub(1);
    }

    pub fn verdict(&self) -> Option<Verdict> {
        let at_end = self.step + 1 >= self.len();
        match &self.trace {
            None => None,
            Some(_) if !at_end => Some(Verdict::Running),
            Some(Trace::Fa(trace)) => Some(match trace.verdict {
                lexomata_core::automata::FaVerdict::Accepted => Verdict::Accepted,
                lexomata_core::automata::FaVerdict::Rejected => Verdict::Rejected,
                lexomata_core::automata::FaVerdict::StepLimit => Verdict::StepLimit,
            }),
            Some(Trace::Tm { snapshots, .. }) => snapshots.last().map(|s| match s.status {
                TmStatus::Accepted => Verdict::Accepted,
                TmStatus::Rejected => Verdict::Rejected,
                TmStatus::StepLimit | TmStatus::Running => Verdict::StepLimit,
            }),
        }
    }

    pub fn run(&mut self, project: &LexoProject) {
        self.error = None;
        self.playing = false;
        self.step = 0;
        self.signature = project.updated_at.clone();
        let result = if project.machine_type.is_turing() {
            run_tm(project, &self.input)
        } else {
            simulate_fa(project, &self.input, 0)
                .map(Trace::Fa)
                .map_err(|e| e.message)
        };
        match result {
            Ok(trace) => self.trace = Some(trace),
            Err(message) => {
                self.trace = None;
                self.error = Some(message);
            }
        }
    }

    pub fn invalidate_if_stale(&mut self, project: &LexoProject) {
        if self.trace.is_some() && self.signature != project.updated_at {
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.trace = None;
        self.step = 0;
        self.playing = false;
        self.error = None;
    }

    pub fn len(&self) -> usize {
        match &self.trace {
            Some(Trace::Fa(trace)) => trace.steps.len(),
            Some(Trace::Tm { snapshots, .. }) => snapshots.len(),
            None => 0,
        }
    }

    pub fn forward(&mut self) {
        if self.step + 1 < self.len() {
            self.step += 1;
        } else {
            self.playing = false;
        }
    }

    pub fn back(&mut self) {
        self.step = self.step.saturating_sub(1);
    }

    pub fn tick(&mut self, now_ms: u64) -> bool {
        if !self.playing {
            return false;
        }
        if now_ms.saturating_sub(self.last_tick_ms) >= self.speed_ms {
            self.last_tick_ms = now_ms;
            self.forward();
        }
        true
    }

    pub fn active_states(&self) -> HashSet<String> {
        match &self.trace {
            Some(Trace::Fa(trace)) => trace
                .steps
                .get(self.step)
                .map(|s| s.active_state_ids.iter().cloned().collect())
                .unwrap_or_default(),
            Some(Trace::Tm { snapshots, .. }) => snapshots
                .get(self.step)
                .map(|s| HashSet::from([s.current_state_id.clone()]))
                .unwrap_or_default(),
            None => HashSet::new(),
        }
    }

    pub fn fired_transitions(&self) -> HashSet<String> {
        match &self.trace {
            Some(Trace::Fa(trace)) => trace
                .steps
                .get(self.step)
                .map(|s| {
                    // Las aristas multicarácter a medio leer se resaltan como disparadas.
                    s.fired_transition_ids
                        .iter()
                        .cloned()
                        .chain(
                            s.pending_transitions
                                .iter()
                                .map(|p| p.transition_id.clone()),
                        )
                        .collect()
                })
                .unwrap_or_default(),
            Some(Trace::Tm { fired, .. }) => fired
                .get(self.step)
                .cloned()
                .flatten()
                .into_iter()
                .collect(),
            None => HashSet::new(),
        }
    }
}

fn run_tm(project: &LexoProject, input: &str) -> Result<Trace, String> {
    let first = tm_init(project, &[input.to_owned()]).map_err(|e| e.message)?;
    let mut runtime = TmRuntimeState::from_snapshot(&first);
    let mut snapshots = vec![first];
    let mut fired = vec![None];
    while runtime.status == TmStatus::Running && snapshots.len() < TM_INTERACTIVE_LIMIT {
        let result = tm_step(project, &runtime).map_err(|e| e.message)?;
        runtime = TmRuntimeState::from_snapshot(&result.snapshot);
        fired.push(result.fired_transition_id);
        snapshots.push(result.snapshot);
    }
    if let Some(last) = snapshots.last_mut() {
        if last.status == TmStatus::Running {
            last.status = TmStatus::StepLimit;
        }
    }
    Ok(Trace::Tm { snapshots, fired })
}
