//! Fachada de edición que usan ambas interfaces.

use crate::actions::{apply_action, Action, ActionOutcome};
use crate::history::{History, COALESCE_WINDOW_MS};
use lexomata_core::error::EngineError;
use lexomata_core::model::LexoProject;

/// Proyecto + historial. La UI solo lee [`Editor::project`] y envía acciones.
#[derive(Debug, Clone)]
pub struct Editor {
    history: History,
}

impl Editor {
    pub fn new(project: LexoProject) -> Self {
        Self {
            history: History::new(project),
        }
    }

    pub fn project(&self) -> &LexoProject {
        self.history.present()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Abre otro proyecto y limpia el historial.
    pub fn reset(&mut self, project: LexoProject) {
        self.history.reset(project);
    }

    fn edit(
        &mut self,
        action: &Action,
        now: &str,
    ) -> Result<(LexoProject, ActionOutcome), EngineError> {
        let mut next = self.history.present().clone();
        let outcome = apply_action(&mut next, action)?;
        if outcome.changed {
            next.updated_at = now.to_owned();
        }
        Ok((next, outcome))
    }

    fn time_travel(&mut self, action: &Action) -> Option<ActionOutcome> {
        let changed = match action {
            Action::Undo => self.history.undo(),
            Action::Redo => self.history.redo(),
            _ => return None,
        };
        Some(ActionOutcome {
            changed,
            created_ids: Vec::new(),
        })
    }

    /// Aplica una acción con su propio punto de deshacer. `now` es ISO-8601.
    pub fn apply(&mut self, action: &Action, now: &str) -> Result<ActionOutcome, EngineError> {
        if let Some(outcome) = self.time_travel(action) {
            return Ok(outcome);
        }
        let (next, outcome) = self.edit(action, now)?;
        if outcome.changed {
            if self.history.in_transaction() {
                self.history.update(next);
            } else {
                self.history.commit(next);
            }
        }
        Ok(outcome)
    }

    /// Aplica agrupando con cambios recientes de la misma `key` (p. ej. teclear una etiqueta).
    pub fn apply_coalesced(
        &mut self,
        key: &str,
        action: &Action,
        now: &str,
        now_ms: u64,
    ) -> Result<ActionOutcome, EngineError> {
        if let Some(outcome) = self.time_travel(action) {
            return Ok(outcome);
        }
        let (next, outcome) = self.edit(action, now)?;
        if outcome.changed {
            self.history
                .commit_coalesced(key, next, now_ms, COALESCE_WINDOW_MS);
        }
        Ok(outcome)
    }

    /// Sustituye el proyecto por uno derivado (AFN → AFD, minimizar…) con su
    /// propio punto de deshacer. Equivale a `store.commit(() => next)` en la web.
    pub fn commit_project(&mut self, mut next: LexoProject, now: &str) {
        next.updated_at = now.to_owned();
        self.history.commit(next);
    }

    /// Abre una transacción: las acciones siguientes forman un único paso de deshacer.
    pub fn begin_transaction(&mut self) {
        self.history.begin_transaction();
    }

    pub fn end_transaction(&mut self) {
        self.history.end_transaction();
    }
}
