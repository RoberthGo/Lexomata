//! Historial deshacer/rehacer. Port de `state/useProjectStore.ts`.

use lexomata_core::model::LexoProject;

/// Pasos máximos de deshacer.
pub const HISTORY_LIMIT: usize = 60;
/// Ventana por defecto para agrupar cambios consecutivos del mismo campo.
pub const COALESCE_WINDOW_MS: u64 = 600;

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    past: Vec<LexoProject>,
    present: LexoProject,
    future: Vec<LexoProject>,
    transaction_start: Option<LexoProject>,
    coalesce: Option<(String, u64)>,
}

impl History {
    pub fn new(project: LexoProject) -> Self {
        Self {
            past: Vec::new(),
            present: project,
            future: Vec::new(),
            transaction_start: None,
            coalesce: None,
        }
    }

    pub fn present(&self) -> &LexoProject {
        &self.present
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Reemplaza el proyecto y limpia el historial (abrir, ejemplo, nuevo).
    pub fn reset(&mut self, project: LexoProject) {
        *self = Self::new(project);
    }

    fn push_past(&mut self, project: LexoProject) {
        self.past.push(project);
        if self.past.len() > HISTORY_LIMIT {
            let overflow = self.past.len() - HISTORY_LIMIT;
            self.past.drain(..overflow);
        }
    }

    /// Registra `next` como nuevo presente con un punto de deshacer.
    pub fn commit(&mut self, next: LexoProject) {
        self.coalesce = None;
        if next == self.present {
            return;
        }
        let previous = std::mem::replace(&mut self.present, next);
        self.push_past(previous);
        self.future.clear();
    }

    /// Igual que [`Self::commit`], pero agrupa cambios con la misma `key`
    /// dentro de `window_ms` en un solo paso de deshacer.
    pub fn commit_coalesced(&mut self, key: &str, next: LexoProject, now_ms: u64, window_ms: u64) {
        let can_coalesce = matches!(&self.coalesce, Some((k, at)) if k == key && now_ms.saturating_sub(*at) <= window_ms);
        self.coalesce = Some((key.to_owned(), now_ms));
        if next == self.present {
            return;
        }
        if can_coalesce && !self.past.is_empty() {
            self.present = next;
        } else {
            let previous = std::mem::replace(&mut self.present, next);
            self.push_past(previous);
        }
        self.future.clear();
    }

    /// Cambia el presente sin registrar historial (vista previa de arrastres).
    pub fn update(&mut self, next: LexoProject) {
        if next == self.present {
            return;
        }
        self.present = next;
        self.future.clear();
    }

    /// Inicia una transacción (p. ej. arrastre): los `update` intermedios
    /// se registran como un único paso al cerrarla.
    pub fn begin_transaction(&mut self) {
        self.transaction_start = Some(self.present.clone());
    }

    pub fn end_transaction(&mut self) {
        let Some(start) = self.transaction_start.take() else {
            return;
        };
        if start != self.present {
            self.push_past(start);
            self.future.clear();
        }
    }

    pub fn in_transaction(&self) -> bool {
        self.transaction_start.is_some()
    }

    pub fn undo(&mut self) -> bool {
        self.transaction_start = None;
        self.coalesce = None;
        let Some(previous) = self.past.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.present, previous);
        self.future.push(current);
        if self.future.len() > HISTORY_LIMIT {
            self.future.remove(0);
        }
        true
    }

    pub fn redo(&mut self) -> bool {
        self.transaction_start = None;
        self.coalesce = None;
        let Some(next) = self.future.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.present, next);
        self.push_past(current);
        true
    }
}
