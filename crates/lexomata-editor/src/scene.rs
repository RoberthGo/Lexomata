//! Escena lista para dibujar: lo que ambas UIs pintan en el lienzo.
//!
//! La web y egui recorren la misma lista de aristas con la misma geometría y
//! la misma etiqueta, así que el diagrama es idéntico salvo el rasterizado.

use crate::geometry::{edge_geometry_routed, EdgeGeometry};
use crate::labels::{edge_groups, grouped_label, has_reverse};
use lexomata_core::model::LexoProject;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneEdge {
    /// Clave estable `from->to`.
    pub key: String,
    pub from: String,
    pub to: String,
    pub transition_ids: Vec<String>,
    /// Texto de la etiqueta (puede tener varias líneas en MT).
    pub label: String,
    /// Tamaño de la caja de la etiqueta en unidades de mundo.
    pub label_size: (f64, f64),
    /// Primer comentario no vacío del grupo.
    pub note: Option<String>,
    pub geometry: EdgeGeometry,
}

/// Línea de etiqueta en el lienzo (px de mundo).
pub const LABEL_LINE_HEIGHT: f64 = 14.0;

/// Caja de etiqueta: misma fórmula que `GraphCanvas.tsx`.
pub fn label_size(label: &str) -> (f64, f64) {
    let lines: Vec<&str> = label.split('\n').collect();
    let longest = lines
        .iter()
        .map(|l| l.encode_utf16().count())
        .max()
        .unwrap_or(0);
    (
        (longest as f64 * 6.5 + 16.0).max(26.0),
        lines.len() as f64 * LABEL_LINE_HEIGHT + 6.0,
    )
}

/// Aristas agrupadas por `(from, to)` con su geometría.
pub fn scene_edges(project: &LexoProject) -> Vec<SceneEdge> {
    edge_groups(project)
        .into_iter()
        .filter_map(|group| {
            let from = project.state(group.from)?;
            let to = project.state(group.to)?;
            let geometry = edge_geometry_routed(
                from,
                to,
                group.curve_offset(),
                has_reverse(project, group.from, group.to),
                &project.states,
            );
            let label = grouped_label(project, &group.transitions);
            Some(SceneEdge {
                key: format!("{}->{}", group.from, group.to),
                from: group.from.to_owned(),
                to: group.to.to_owned(),
                transition_ids: group.transitions.iter().map(|t| t.id.clone()).collect(),
                label_size: label_size(&label),
                note: group
                    .transitions
                    .iter()
                    .filter_map(|t| t.comment.as_deref().map(str::trim))
                    .find(|c| !c.is_empty())
                    .map(str::to_owned),
                label,
                geometry,
            })
        })
        .collect()
}
