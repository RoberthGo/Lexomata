//! Modelo de edición compartido de Lexomata.
//!
//! Todo lo que una interfaz (React vía WASM o egui nativo) necesita para editar
//! un proyecto vive aquí, para que ambas se comporten exactamente igual:
//!
//! - [`actions`]: intenciones del usuario con nombre estable ([`Action`]).
//! - [`ops`]: operaciones puras sobre [`LexoProject`] (port de `model/project.ts`).
//! - [`history`]: deshacer/rehacer con coalescencia y transacciones.
//! - [`geometry`]: aristas, lazos, cámara y hit-testing independientes del renderer.
//! - [`layout`]: auto-layout determinista.
//! - [`labels`]: etiquetas y alfabetos tal como se muestran en la UI.
//! - [`normalize`]: carga tolerante de archivos `.lexo`.
//!
//! Este crate no conoce relojes ni generadores aleatorios: el llamador pasa la
//! marca de tiempo (`now`) y los identificadores externos, lo que hace que todo
//! sea determinista y comprobable con fixtures compartidos.

pub mod actions;
pub mod editor;
pub mod geometry;
pub mod history;
pub mod labels;
pub mod layout;
pub mod normalize;
pub mod ops;
pub mod scene;

pub use actions::{Action, ActionOutcome, EdgeRef};
pub use editor::Editor;
pub use history::History;
pub use lexomata_core::model::LexoProject;
