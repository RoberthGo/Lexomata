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

/// Distancia (mundo) del control de curvatura al borde derecho de la etiqueta.
pub const CURVE_HANDLE_GAP: f64 = 8.0;
/// Radio visible (mundo) del control de curvatura.
pub const CURVE_HANDLE_RADIUS: f64 = 5.0;

impl SceneEdge {
    /// Centro del control de curvatura (solo existe en aristas que no son lazos).
    pub fn curve_handle(&self) -> Option<crate::geometry::Point> {
        (self.from != self.to).then(|| {
            crate::geometry::Point::new(
                self.geometry.label.x + self.label_size.0 / 2.0 + CURVE_HANDLE_GAP,
                self.geometry.label.y,
            )
        })
    }

    /// ¿Cae `world` sobre el control de curvatura? `slack` amplía el radio
    /// (unos píxeles de pantalla pasados a mundo) para poder agarrarlo.
    pub fn hits_curve_handle(&self, world: crate::geometry::Point, slack: f64) -> bool {
        self.curve_handle()
            .is_some_and(|h| (world.x - h.x).hypot(world.y - h.y) <= CURVE_HANDLE_RADIUS + slack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;
    use crate::ops::{add_state, add_transition, create_project};
    use lexomata_core::model::MachineType;

    fn project() -> LexoProject {
        let mut p = create_project(MachineType::Dfa, "t", "p", "2026-11-28T00:00:00Z");
        p.states[0].x = 0.0;
        p.states[0].y = 0.0;
        let b = add_state(&mut p, 200.0, 0.0);
        let a = p.states[0].id.clone();
        add_transition(&mut p, &a, &b, None);
        p
    }

    #[test]
    fn curve_handle_sits_right_of_label_and_is_only_hit_near_it() {
        let edges = scene_edges(&project());
        let edge = &edges[0];
        let handle = edge.curve_handle().expect("handle");
        assert!(handle.x > edge.geometry.label.x + edge.label_size.0 / 2.0);
        assert!(edge.hits_curve_handle(handle, 0.0));
        // El trazo de la arista, lejos del control, no es el control.
        assert!(!edge.hits_curve_handle(Point::new(40.0, edge.geometry.label.y), 4.0));
        assert!(!edge.hits_curve_handle(Point::new(handle.x + 12.0, handle.y), 4.0));
    }

    #[test]
    fn self_loops_have_no_curve_handle() {
        let mut p = project();
        p.transitions[0].to = p.transitions[0].from.clone();
        let edges = scene_edges(&p);
        assert!(edges[0].curve_handle().is_none());
    }
}
