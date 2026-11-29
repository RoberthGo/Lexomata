//! Abrir y guardar `.lexo` / `.jff` con diálogos nativos.

use lexomata_core::formats::{export_jflap_xml, import_jflap_xml};
use lexomata_core::model::LexoProject;
use lexomata_editor::normalize::normalize_json;
use lexomata_editor::ops::project_file_name;
use std::path::{Path, PathBuf};

pub fn open_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Proyectos Lexomata", &["lexo", "jff"])
        .add_filter("Proyecto Lexomata", &["lexo"])
        .add_filter("JFLAP", &["jff"])
        .pick_file()
}

pub fn save_dialog(project: &LexoProject) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Proyecto Lexomata", &["lexo"])
        .add_filter("JFLAP", &["jff"])
        .set_file_name(project_file_name(project, "lexo"))
        .save_file()
}

pub fn save_jff_dialog(project: &LexoProject) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("JFLAP", &["jff"])
        .set_file_name(project_file_name(project, "jff"))
        .save_file()
}

fn is_jff(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("jff"))
}

pub fn load(path: &Path, fallback_id: &str, now: &str) -> Result<LexoProject, String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    if is_jff(path) {
        import_jflap_xml(&text).map_err(|e| e.message)
    } else {
        normalize_json(&text, fallback_id, now).map_err(|e| e.message)
    }
}

pub fn save(path: &Path, project: &LexoProject) -> Result<(), String> {
    let text = if is_jff(path) {
        export_jflap_xml(project).map_err(|e| e.message)?
    } else {
        serde_json::to_string_pretty(project).map_err(|e| e.to_string())?
    };
    std::fs::write(path, text).map_err(|e| format!("No se pudo guardar: {e}"))
}
