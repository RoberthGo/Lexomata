//! Motor formal de Lexomata.
//!
//! Este crate es Rust puro: no conoce la UI, el DOM, WASM ni la red.
//! Toda la lógica de autómatas finitos y máquinas de Turing vive aquí.

pub mod automata;
pub mod error;
pub mod examples;
pub mod formal;
pub mod formats;
pub mod model;
pub mod pattern;
pub mod turing;
pub mod validation;

pub use error::{EngineError, EngineErrorCode};
pub use formal::{get_formal_definition, FormalDefinition, FormalTransitionRow};
pub use model::{LexoProject, MachineType, SCHEMA_VERSION};
pub use pattern::{Pattern, PatternError};
pub use validation::{validate_machine, ValidationReport, ValidationWarning, WarningCode};

/// Versión del motor, tomada del manifiesto del crate.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Devuelve la versión actual del motor.
pub fn engine_version() -> &'static str {
    ENGINE_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_version_is_not_empty() {
        assert!(!engine_version().is_empty());
    }
}
