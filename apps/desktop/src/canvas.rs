//! Lienzo del grafo. Dibuja `lexomata_editor::scene` y emite acciones.

use crate::icons;
use crate::theme::{alpha, mono_font, radius, ui_font, Palette};
use crate::widgets::{self, Btn};
use eframe::egui::{
    self, epaint::CubicBezierShape, epaint::QuadraticBezierShape, Align2, Color32, Pos2, Rect,
    Sense, Shape, Stroke, StrokeKind, UiBuilder, Vec2,
};
use lexomata_core::model::LexoProject;
use lexomata_design::{self as design, ui as dui};
use lexomata_editor::actions::StatePatch;
use lexomata_editor::geometry::{
    curve_offset_from_drag, hit_link_ring, hit_link_target, hit_state, snap_to_grid, Camera,
    EdgePath, Point, GRID_SIZE, NODE_RADIUS,
};
use lexomata_editor::ops::js_round;
use lexomata_editor::scene::{scene_edges, SceneEdge, LABEL_LINE_HEIGHT};
use lexomata_editor::{Action, EdgeRef};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    State,
    Transition,
    Erase,
}

impl Tool {
    /// Herramienta por id de design/ui.toml (`select`, `state`, `transition`, `erase`).
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "select" => Some(Self::Select),
            "state" => Some(Self::State),
            "transition" => Some(Self::Transition),
            "erase" => Some(Self::Erase),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    None,
    State(String),
    Edge {
        from: String,
        to: String,
    },
    /// Varias aristas elegidas con Ctrl+clic (siempre 2 o más).
    Edges(Vec<EdgeRef>),
}

impl Selection {
    /// Aristas que abarca la selección (vacío si no hay aristas).
    pub fn edges(&self) -> Vec<EdgeRef> {
        match self {
            Self::Edge { from, to } => vec![EdgeRef {
                from: from.clone(),
                to: to.clone(),
            }],
            Self::Edges(edges) => edges.clone(),
            _ => Vec::new(),
        }
    }

    pub fn has_edge(&self, from: &str, to: &str) -> bool {
        match self {
            Self::Edge { from: f, to: t } => f == from && t == to,
            Self::Edges(edges) => edges.iter().any(|e| e.from == from && e.to == to),
            _ => false,
        }
    }

    /// Ctrl+clic sobre una arista: la añade o la quita (como `toggleEdgeInSelection` de la web).
    pub fn toggle_edge(&self, from: String, to: String) -> Self {
        let mut edges = self.edges();
        if let Some(index) = edges.iter().position(|e| e.from == from && e.to == to) {
            edges.remove(index);
        } else {
            edges.push(EdgeRef { from, to });
        }
        Self::from_edges(edges)
    }

    /// Selección tras invertir: cada arista apunta al revés (los lazos quedan igual).
    pub fn inverted(&self) -> Self {
        match self {
            Self::Edge { from, to } => Self::Edge {
                from: to.clone(),
                to: from.clone(),
            },
            Self::Edges(edges) => Self::Edges(
                edges
                    .iter()
                    .map(|e| EdgeRef {
                        from: e.to.clone(),
                        to: e.from.clone(),
                    })
                    .collect(),
            ),
            other => other.clone(),
        }
    }

    fn from_edges(mut edges: Vec<EdgeRef>) -> Self {
        match edges.len() {
            0 => Self::None,
            1 => {
                let edge = edges.remove(0);
                Self::Edge {
                    from: edge.from,
                    to: edge.to,
                }
            }
            _ => Self::Edges(edges),
        }
    }
}

enum Drag {
    State {
        id: String,
        offset: Point,
    },
    /// Enlace desde el borde de un estado: al soltar sobre otro crea la transición.
    Link {
        from: String,
        left_source: bool,
    },
    Curve {
        from: String,
        to: String,
    },
    Pan,
}

/// Lo que el lienzo pide a la aplicación.
pub enum Command {
    Apply {
        action: Action,
        select_created: bool,
    },
    BeginTransaction,
    EndTransaction,
    /// "Editar reglas": seleccionar la arista y abrir el inspector.
    EditEdge {
        from: String,
        to: String,
    },
}

pub struct Canvas {
    pub camera: Camera,
    pub tool: Tool,
    pub selection: Selection,
    pub snap: bool,
    pub show_grid: bool,
    pub fit_requested: bool,
    pub show_notes: bool,
    pending_from: Option<String>,
    /// "Reubicar" arista: (origen, destino, nuevo origen elegido).
    relocating: Option<(String, String, Option<String>)>,
    drag: Option<Drag>,
    context_target: Option<Target>,
}

#[derive(Clone)]
enum Target {
    State(String),
    Edge {
        from: String,
        to: String,
        ids: Vec<String>,
    },
}

pub struct SimHighlight<'a> {
    pub active_states: &'a HashSet<String>,
    pub fired_transitions: &'a HashSet<String>,
    /// Estados con avisos de validación: id -> (mensaje, es error). Se marcan en el nodo.
    pub issues: &'a std::collections::HashMap<String, (String, bool)>,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            camera: Camera::default(),
            tool: Tool::Select,
            selection: Selection::None,
            snap: true,
            show_grid: true,
            fit_requested: true,
            show_notes: true,
            pending_from: None,
            relocating: None,
            drag: None,
            context_target: None,
        }
    }
}

impl Canvas {
    fn to_screen(&self, origin: Pos2, world: Point) -> Pos2 {
        let s = self.camera.world_to_screen(world);
        origin + Vec2::new(s.x as f32, s.y as f32)
    }

    fn to_world(&self, origin: Pos2, screen: Pos2) -> Point {
        let local = screen - origin;
        self.camera
            .screen_to_world(Point::new(local.x as f64, local.y as f64))
    }

    fn snap_point(&self, p: Point) -> Point {
        if self.snap {
            Point::new(snap_to_grid(p.x, GRID_SIZE), snap_to_grid(p.y, GRID_SIZE))
        } else {
            Point::new(js_round(p.x), js_round(p.y))
        }
    }

    pub fn cancel(&mut self) {
        self.pending_from = None;
        self.relocating = None;
        self.tool = Tool::Select;
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.camera.zoom = lexomata_editor::geometry::clamp_zoom(self.camera.zoom * factor);
    }

    fn hit(&self, project: &LexoProject, edges: &[SceneEdge], world: Point) -> Option<Target> {
        if let Some(state) = hit_state(&project.states, world) {
            return Some(Target::State(state.id.clone()));
        }
        let tolerance = 8.0 / self.camera.zoom;
        edges
            .iter()
            .find(|e| {
                let (w, h) = e.label_size;
                let inside_label = (world.x - e.geometry.label.x).abs() <= w / 2.0
                    && (world.y - e.geometry.label.y).abs() <= h / 2.0;
                inside_label || e.geometry.distance_to(world) <= tolerance
            })
            .map(|e| Target::Edge {
                from: e.from.clone(),
                to: e.to.clone(),
                ids: e.transition_ids.clone(),
            })
    }

    /// Qué arrastra un gesto que empieza en `world` (precedencia igual que la web):
    /// Espacio/botón central → lienzo; borde de estado → enlace; interior → mover
    /// estado; control de curvatura de la arista seleccionada → curvar; cualquier
    /// otra cosa (fondo, trazo o etiqueta de arista) → mover el lienzo.
    fn pick_drag(
        &self,
        project: &LexoProject,
        edges: &[SceneEdge],
        world: Point,
        force_pan: bool,
    ) -> Drag {
        if force_pan || self.tool != Tool::Select {
            return Drag::Pan;
        }
        if let Some(st) = hit_link_ring(&project.states, world) {
            return Drag::Link {
                from: st.id.clone(),
                left_source: false,
            };
        }
        if let Some(st) = hit_state(&project.states, world) {
            return Drag::State {
                id: st.id.clone(),
                offset: Point::new(world.x - st.x, world.y - st.y),
            };
        }
        // Holgura de ~4 px de pantalla para agarrar el control sin tener que acertar al píxel.
        let slack = 4.0 / self.camera.zoom;
        if let Some(edge) = edges
            .iter()
            .find(|e| self.selection.has_edge(&e.from, &e.to) && e.hits_curve_handle(world, slack))
        {
            return Drag::Curve {
                from: edge.from.clone(),
                to: edge.to.clone(),
            };
        }
        Drag::Pan
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        project: &LexoProject,
        palette: &Palette,
        sim: &SimHighlight<'_>,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        let origin = rect.min;

        if self.fit_requested {
            self.camera = lexomata_editor::geometry::fit_camera(
                &project.states,
                rect.width() as f64,
                rect.height() as f64,
            );
            self.fit_requested = false;
        }

        let edges = scene_edges(project);
        let pointer = response
            .hover_pos()
            .or_else(|| ui.input(|i| i.pointer.interact_pos()));
        let world_pointer = pointer.map(|p| self.to_world(origin, p));

        // --- Zoom con rueda / pellizco, anclado al cursor ---
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = pinch as f64 * (1.0 + scroll as f64 * 0.0015);
            if (factor - 1.0).abs() > f64::EPSILON {
                if let Some(p) = pointer {
                    let local = p - origin;
                    self.camera.zoom_at(
                        Point::new(local.x as f64, local.y as f64),
                        self.camera.zoom * factor,
                    );
                }
            }
        }

        // --- Arrastres ---
        let middle = ui.input(|i| i.pointer.middle_down());
        let space = ui.input(|i| i.key_down(egui::Key::Space));
        if response.drag_started() {
            // egui avisa del arrastre tras unos píxeles de movimiento: el objetivo
            // se decide donde se pulsó, no donde está ya el puntero (si no, un pan
            // que empieza junto a una arista o un estado los agarraba "a veces").
            let press = ui
                .input(|i| i.pointer.press_origin())
                .or(pointer)
                .map(|p| self.to_world(origin, p));
            if let Some(world) = press {
                let drag = self.pick_drag(project, &edges, world, middle || space);
                match &drag {
                    Drag::Link { from, .. } => self.selection = Selection::State(from.clone()),
                    Drag::State { id, .. } => {
                        self.selection = Selection::State(id.clone());
                        commands.push(Command::BeginTransaction);
                    }
                    Drag::Curve { .. } => commands.push(Command::BeginTransaction),
                    Drag::Pan => {}
                }
                self.drag = Some(drag);
            }
        }
        if response.dragged() {
            if let Some(Drag::Link { from, left_source }) = &mut self.drag {
                if let (Some(world), Some(src)) = (world_pointer, project.state(from)) {
                    let d = (world.x - src.x).hypot(world.y - src.y);
                    if d > NODE_RADIUS + lexomata_editor::geometry::LINK_RING_OUTER {
                        *left_source = true;
                    }
                }
            }
            match &self.drag {
                Some(Drag::State { id, offset }) => {
                    if let Some(world) = world_pointer {
                        let target =
                            self.snap_point(Point::new(world.x - offset.x, world.y - offset.y));
                        let moved = project
                            .state(id)
                            .is_some_and(|s| s.x != target.x || s.y != target.y);
                        if moved {
                            commands.push(Command::Apply {
                                action: Action::UpdateState {
                                    id: id.clone(),
                                    patch: StatePatch {
                                        x: Some(target.x),
                                        y: Some(target.y),
                                        ..Default::default()
                                    },
                                },
                                select_created: false,
                            });
                        }
                    }
                }
                Some(Drag::Curve { from, to }) => {
                    if let (Some(world), Some(a), Some(b)) =
                        (world_pointer, project.state(from), project.state(to))
                    {
                        let offset = curve_offset_from_drag(
                            Point::new(a.x, a.y),
                            Point::new(b.x, b.y),
                            world,
                        );
                        let ids: Vec<String> = project
                            .transitions
                            .iter()
                            .filter(|t| &t.from == from && &t.to == to && t.curve_offset != offset)
                            .map(|t| t.id.clone())
                            .collect();
                        for id in ids {
                            commands.push(Command::Apply {
                                action: Action::UpdateTransition {
                                    id,
                                    patch: lexomata_editor::actions::TransitionPatch {
                                        curve_offset: Some(offset),
                                        ..Default::default()
                                    },
                                },
                                select_created: false,
                            });
                        }
                    }
                }
                Some(Drag::Link { .. }) => {}
                Some(Drag::Pan) => {
                    let delta = response.drag_delta();
                    self.camera.x -= delta.x as f64 / self.camera.zoom;
                    self.camera.y -= delta.y as f64 / self.camera.zoom;
                }
                None => {}
            }
        }
        if response.drag_stopped() {
            if matches!(self.drag, Some(Drag::State { .. } | Drag::Curve { .. })) {
                commands.push(Command::EndTransaction);
            }
            if let (Some(Drag::Link { from, left_source }), Some(world)) =
                (self.drag.take(), world_pointer)
            {
                // Soltar en otro estado crea la arista; volver al mismo tras salir crea un lazo.
                if let Some(to) = hit_link_target(&project.states, world).map(|st| st.id.clone()) {
                    if to != from || left_source {
                        self.selection = Selection::Edge {
                            from: from.clone(),
                            to: to.clone(),
                        };
                        commands.push(Command::Apply {
                            action: Action::AddTransition {
                                from,
                                to,
                                rule: None,
                            },
                            select_created: false,
                        });
                    }
                }
            }
            self.drag = None;
        }
        if self.tool == Tool::Select && self.drag.is_none() {
            if let Some(w) = world_pointer {
                match self.pick_drag(project, &edges, w, false) {
                    Drag::Link { .. } => ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair),
                    Drag::Curve { .. } => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                    _ => {}
                }
            }
        }

        // --- Clics ---
        if response.clicked() {
            'click: {
                if let Some(world) = world_pointer {
                    let target = self.hit(project, &edges, world);
                    if let Some((from, to, next_from)) = self.relocating.clone() {
                        if let Some(Target::State(id)) = target {
                            match next_from {
                                None => self.relocating = Some((from, to, Some(id))),
                                Some(new_from) => {
                                    self.relocating = None;
                                    self.selection = Selection::Edge {
                                        from: new_from.clone(),
                                        to: id.clone(),
                                    };
                                    commands.push(Command::Apply {
                                        action: Action::ReassignEdgeGroup {
                                            from,
                                            to,
                                            next_from: new_from,
                                            next_to: id,
                                        },
                                        select_created: false,
                                    });
                                }
                            }
                        }
                        break 'click;
                    }
                    match self.tool {
                        Tool::Select => {
                            let ctrl = ui.input(|i| i.modifiers.command);
                            if let (true, Some(Target::Edge { from, to, .. })) = (ctrl, &target) {
                                self.selection =
                                    self.selection.toggle_edge(from.clone(), to.clone());
                                break 'click;
                            }
                            self.selection = match target {
                                Some(Target::State(id)) => Selection::State(id),
                                Some(Target::Edge { from, to, .. }) => Selection::Edge { from, to },
                                None => Selection::None,
                            };
                        }
                        Tool::State => {
                            if target.is_none() {
                                let p = self.snap_point(world);
                                commands.push(Command::Apply {
                                    action: Action::AddState { x: p.x, y: p.y },
                                    select_created: true,
                                });
                            }
                        }
                        Tool::Transition => match (target, self.pending_from.take()) {
                            (Some(Target::State(to)), Some(from)) => {
                                self.selection = Selection::Edge {
                                    from: from.clone(),
                                    to: to.clone(),
                                };
                                commands.push(Command::Apply {
                                    action: Action::AddTransition {
                                        from,
                                        to,
                                        rule: None,
                                    },
                                    select_created: false,
                                });
                            }
                            (Some(Target::State(from)), None) => self.pending_from = Some(from),
                            _ => {}
                        },
                        Tool::Erase => match target {
                            Some(Target::State(id)) => commands.push(Command::Apply {
                                action: Action::RemoveStates { ids: vec![id] },
                                select_created: false,
                            }),
                            Some(Target::Edge { ids, .. }) => commands.push(Command::Apply {
                                action: Action::RemoveTransitions { ids },
                                select_created: false,
                            }),
                            None => {}
                        },
                    }
                }
            }
        }
        if response.double_clicked() && self.tool == Tool::Select {
            if let Some(world) = world_pointer {
                if self.hit(project, &edges, world).is_none() {
                    let p = self.snap_point(world);
                    commands.push(Command::Apply {
                        action: Action::AddState { x: p.x, y: p.y },
                        select_created: true,
                    });
                }
            }
        }
        if response.secondary_clicked() {
            self.context_target = world_pointer.and_then(|w| self.hit(project, &edges, w));
        }
        response.context_menu(|ui| self.context_menu(ui, project, palette, &mut commands));

        // --- Pintado (mismos trazos y colores que GraphCanvas.tsx) ---
        painter.rect_filled(rect, 0.0, palette.bg_canvas);
        if self.show_grid {
            self.paint_grid(&painter, rect, palette.bg_dot_grid);
        }
        let zoom = self.camera.zoom as f32;
        let edge_state = |edge: &SceneEdge| {
            let active = edge
                .transition_ids
                .iter()
                .any(|id| sim.fired_transitions.contains(id));
            let selected = self.selection.has_edge(&edge.from, &edge.to);
            (active, selected)
        };
        for edge in &edges {
            let (active, selected) = edge_state(edge);
            let color = if active {
                palette.accent_active
            } else if selected {
                palette.accent_selection
            } else {
                palette.text_secondary
            };
            let width = if active || selected { 2.2 } else { 1.5 };
            self.paint_edge(&painter, origin, edge, color, width * zoom, active, zoom);
        }
        // Las etiquetas van encima de todas las aristas para que ninguna línea las tache.
        for edge in &edges {
            let (active, selected) = edge_state(edge);
            self.paint_edge_label(&painter, origin, edge, palette, zoom, active, selected);
        }
        if let (Some(Drag::Link { from, .. }), Some(p)) = (&self.drag, pointer) {
            if let Some(src) = project.state(from) {
                let start = self.to_screen(origin, Point::new(src.x, src.y));
                painter.extend(Shape::dashed_line(
                    &[start, p],
                    Stroke::new(1.6 * zoom, palette.accent_selection),
                    6.0 * zoom,
                    5.0 * zoom,
                ));
            }
        }
        if let (Some(from), Some(p), Tool::Transition) = (
            self.pending_from.as_ref().and_then(|id| project.state(id)),
            pointer,
            self.tool,
        ) {
            let start = self.to_screen(origin, Point::new(from.x, from.y));
            painter.extend(Shape::dashed_line(
                &[start, p],
                Stroke::new(1.6 * zoom, palette.accent_active),
                6.0 * zoom,
                5.0 * zoom,
            ));
        }
        for state in &project.states {
            let center = self.to_screen(origin, Point::new(state.x, state.y));
            let r = NODE_RADIUS as f32 * zoom;
            let active = sim.active_states.contains(&state.id);
            let selected = self.selection == Selection::State(state.id.clone())
                || self.pending_from.as_deref() == Some(state.id.as_str());
            if state.is_initial {
                let color = if active {
                    palette.accent_active
                } else {
                    palette.text_secondary
                };
                let tip = center - Vec2::new(r + 4.0 * zoom, 0.0);
                let tail = center - Vec2::new(r + 38.0 * zoom, 0.0);
                painter.line_segment(
                    [tail, tip - Vec2::new(6.0 * zoom, 0.0)],
                    Stroke::new(1.6 * zoom, color),
                );
                arrow_head(&painter, tip, Vec2::X, 9.0 * zoom, color);
            }
            let stroke_color = if selected {
                palette.accent_selection
            } else if active {
                palette.accent_active
            } else if state.is_accepting {
                palette.accent_accept
            } else {
                palette.border_strong
            };
            let width = if selected || active { 2.4 } else { 1.6 };
            painter.circle(
                center,
                r,
                palette.bg_surface,
                Stroke::new(width * zoom, stroke_color),
            );
            if active {
                // Estado activo: relleno con el acento suave, sin halo exterior.
                painter.circle_filled(center, r, palette.accent_active_soft);
            }
            if let Some((message, error)) = sim.issues.get(&state.id) {
                let dot = center + Vec2::new(r * 0.72, -r * 0.72);
                let color = if *error {
                    palette.accent_reject
                } else {
                    palette.accent_warning
                };
                painter.circle(
                    dot,
                    5.0 * zoom,
                    color,
                    Stroke::new(2.0 * zoom, palette.bg_canvas),
                );
                if pointer.is_some_and(|p| p.distance(dot) <= 8.0 * zoom.max(1.0)) {
                    response.clone().on_hover_text(message.as_str());
                }
            }
            if state.is_accepting {
                let inner = if active {
                    palette.accent_active
                } else {
                    palette.accent_accept
                };
                painter.circle_stroke(center, r - 6.0 * zoom, Stroke::new(1.2 * zoom, inner));
            }
            painter.text(
                center,
                Align2::CENTER_CENTER,
                &state.label,
                mono_font(node_font_size(&state.label) * zoom),
                palette.text_primary,
            );
            if self.show_notes {
                if let Some(note) = state
                    .comment
                    .as_deref()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                {
                    painter.text(
                        center + Vec2::new(0.0, r + 13.0 * zoom),
                        Align2::CENTER_CENTER,
                        truncate(note, 22),
                        ui_font(9.0 * zoom),
                        palette.text_muted,
                    );
                }
            }
        }

        self.overlays(ui, rect, project, palette);
        commands
    }

    /// Dock flotante, pista central y contador inferior (como en la web).
    fn overlays(&mut self, ui: &mut egui::Ui, rect: Rect, project: &LexoProject, p: &Palette) {
        // Dock: herramientas y vista, en el orden de design/ui.toml.
        let dock_items =
            dui::TOOLS.len() as f32 * 32.0 + 1.0 + dui::VIEW_ACTIONS.len() as f32 * 28.0;
        let dock_rect = Rect::from_min_size(
            rect.min + Vec2::new(12.0, 12.0),
            Vec2::new(40.0, dock_items + 8.0 + 8.0 + 4.0),
        );
        let painter = ui.painter();
        painter.add(
            p.shadow_float
                .as_shape(dock_rect, radius(design::RADIUS_LG)),
        );
        painter.rect(
            dock_rect,
            radius(design::RADIUS_LG),
            alpha(p.bg_surface, 0.85),
            Stroke::new(1.0, p.border_subtle),
            StrokeKind::Inside,
        );
        let mut dock = ui.new_child(
            UiBuilder::new()
                .max_rect(dock_rect.shrink(4.0))
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        dock.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
        for item in dui::TOOLS {
            let Some(tool) = Tool::from_id(item.id) else {
                continue;
            };
            let tip = format!("{} ({})", item.label, item.shortcut);
            let active = self.tool == tool;
            let mut btn = Btn::new(p)
                .icon(icons::by_name(item.icon))
                .icon_size(15.0)
                .height(32.0)
                .min_width(32.0)
                .tooltip(&tip);
            if active {
                btn = btn
                    .colors(p.accent_selection, p.accent_selection_soft)
                    .hover(Some(p.accent_selection), Some(p.accent_selection_soft));
            }
            if btn.show(&mut dock).clicked() {
                self.tool = tool;
                self.pending_from = None;
            }
        }
        let (sep, _) = dock.allocate_exact_size(Vec2::new(20.0, 5.0), Sense::hover());
        dock.painter().hline(
            sep.x_range(),
            sep.center().y,
            Stroke::new(1.0, p.border_subtle),
        );
        for item in dui::VIEW_ACTIONS {
            let tip = format!("{} ({})", item.label, item.shortcut);
            let clicked = Btn::new(p)
                .icon(icons::by_name(item.icon))
                .icon_size(13.0)
                .height(28.0)
                .min_width(32.0)
                .tooltip(&tip)
                .show(&mut dock)
                .clicked();
            if clicked {
                match item.id {
                    "zoom-in" => self.zoom_by(1.2),
                    "zoom-out" => self.zoom_by(1.0 / 1.2),
                    _ => self.fit_requested = true,
                }
            }
        }

        // Pista para lienzo vacío.
        let painter = ui.painter();
        if project.states.len() <= 1 && project.transitions.is_empty() {
            let galley = painter.layout_no_wrap(
                dui::strings::CANVAS_HINT.to_owned(),
                ui_font(design::TEXT_META),
                p.text_secondary,
            );
            let hint = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() + 16.0 + 14.0),
                galley.size() + Vec2::new(28.0, 12.0),
            );
            painter.rect(
                hint,
                radius(design::RADIUS_PILL),
                alpha(p.bg_surface, 0.9),
                Stroke::new(1.0, p.border_subtle),
                StrokeKind::Inside,
            );
            painter.galley(
                hint.center() - galley.size() / 2.0,
                galley,
                p.text_secondary,
            );
        }

        // Zoom, estados, reglas y lo que la herramienta espera.
        let base = Pos2::new(rect.left() + 12.0, rect.bottom() - 12.0 - 18.0);
        let zoom_text = format!("{}%", (self.camera.zoom * 100.0).round());
        let zoom_galley =
            painter.layout_no_wrap(zoom_text, mono_font(design::TEXT_META), p.text_muted);
        let chip = Rect::from_min_size(base, Vec2::new(zoom_galley.size().x + 12.0, 18.0));
        painter.rect(
            chip,
            radius(design::RADIUS_SM),
            alpha(p.bg_surface, 0.8),
            Stroke::new(1.0, p.border_subtle),
            StrokeKind::Inside,
        );
        painter.galley(
            chip.center() - zoom_galley.size() / 2.0,
            zoom_galley,
            p.text_muted,
        );
        let mut x = chip.right() + 8.0;
        let mut put = |text: String, color: Color32| {
            let job = widgets::spaced(&text, ui_font(design::TEXT_META), color, 0.0);
            let galley = painter.layout_job(job);
            painter.galley(
                Pos2::new(x, chip.center().y - galley.size().y / 2.0),
                galley.clone(),
                color,
            );
            x += galley.size().x + 8.0;
        };
        put(
            format!("{} {}", project.states.len(), dui::strings::CANVAS_STATES),
            p.text_muted,
        );
        put(
            format!(
                "{} {}",
                project.transitions.len(),
                dui::strings::CANVAS_RULES
            ),
            p.text_muted,
        );
        if let Some((_, _, next_from)) = &self.relocating {
            let text = if next_from.is_some() {
                "reubicar: clic en nuevo destino · Esc cancela"
            } else {
                "reubicar: clic en nuevo origen · Esc cancela"
            };
            put(text.to_owned(), p.accent_active);
        } else if self.pending_from.is_some() {
            put("elige el destino · Esc cancela".to_owned(), p.accent_active);
        } else if self.tool == Tool::State {
            put("clic para crear estado".to_owned(), p.accent_selection);
        } else if self.tool == Tool::Transition {
            put("clic en origen → destino".to_owned(), p.accent_selection);
        }
    }

    fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        project: &LexoProject,
        p: &Palette,
        commands: &mut Vec<Command>,
    ) {
        let label = |id: &str| {
            project
                .state(id)
                .map(|s| s.label.clone())
                .unwrap_or_else(|| id.to_owned())
        };
        let header = |ui: &mut egui::Ui, text: String| {
            ui.label(
                egui::RichText::new(text)
                    .font(mono_font(design::TEXT_META))
                    .color(p.text_muted),
            );
        };
        let apply = |commands: &mut Vec<Command>, action| {
            commands.push(Command::Apply {
                action,
                select_created: false,
            })
        };
        match self.context_target.clone() {
            Some(Target::State(id)) => {
                header(ui, label(&id));
                if widgets::menu_item(ui, p, icons::FLAG, "Marcar inicial", Some("I"), None, true) {
                    apply(commands, Action::MarkInitial { id: id.clone() });
                }
                if widgets::menu_item(
                    ui,
                    p,
                    icons::CIRCLE_DOT,
                    "Alternar aceptación",
                    Some("A"),
                    None,
                    true,
                ) {
                    apply(commands, Action::ToggleAccepting { id: id.clone() });
                }
                if widgets::menu_item(ui, p, icons::TRASH_2, "Eliminar", Some("Supr"), None, true) {
                    apply(commands, Action::RemoveStates { ids: vec![id] });
                }
            }
            Some(Target::Edge { from, to, ids }) => {
                header(ui, format!("{} → {}", label(&from), label(&to)));
                if widgets::menu_item(ui, p, icons::PENCIL, "Editar reglas", None, None, true) {
                    commands.push(Command::EditEdge {
                        from: from.clone(),
                        to: to.clone(),
                    });
                }
                if widgets::menu_item(
                    ui,
                    p,
                    icons::ARROW_LEFT_RIGHT,
                    "Invertir",
                    None,
                    None,
                    from != to,
                ) {
                    apply(
                        commands,
                        Action::InvertEdgeGroup {
                            from: from.clone(),
                            to: to.clone(),
                        },
                    );
                }
                if widgets::menu_item(ui, p, icons::MOVE, "Reubicar", None, None, true) {
                    self.pending_from = None;
                    self.relocating = Some((from.clone(), to.clone(), None));
                }
                if widgets::menu_item(ui, p, icons::TRASH_2, "Eliminar", None, None, true) {
                    apply(commands, Action::RemoveTransitions { ids });
                }
            }
            None => {
                ui.label(
                    egui::RichText::new(dui::strings::CANVAS_HINT)
                        .font(ui_font(design::TEXT_META))
                        .color(p.text_secondary),
                );
            }
        }
    }

    fn paint_grid(&self, painter: &egui::Painter, rect: Rect, color: Color32) {
        let step = (GRID_SIZE * self.camera.zoom) as f32;
        if step < 8.0 {
            return;
        }
        let start_x = (-(self.camera.x * self.camera.zoom) as f32).rem_euclid(step);
        let start_y = (-(self.camera.y * self.camera.zoom) as f32).rem_euclid(step);
        let dot = (1.1 * self.camera.zoom as f32).clamp(0.6, 1.6);
        let mut y = rect.top() + start_y;
        while y < rect.bottom() {
            let mut x = rect.left() + start_x;
            while x < rect.right() {
                painter.circle_filled(Pos2::new(x, y), dot, color);
                x += step;
            }
            y += step;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_edge(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        edge: &SceneEdge,
        color: Color32,
        width: f32,
        dashed: bool,
        zoom: f32,
    ) {
        let s = |p: Point| self.to_screen(origin, p);
        let stroke = Stroke::new(width, color);
        // La punta de flecha ocupa el final del trazo: se recorta para que no asome.
        let (tip, dir) = edge.geometry.arrow();
        let arrow = 9.0 * zoom;
        if dashed {
            let mut points: Vec<Pos2> = edge.geometry.sample(48).into_iter().map(s).collect();
            if let Some(last) = points.last_mut() {
                *last -= Vec2::new(dir.x as f32, dir.y as f32) * arrow * 0.8;
            }
            painter.extend(Shape::dashed_line(&points, stroke, 7.0 * zoom, 5.0 * zoom));
        } else {
            let end_trim =
                |end: Point| s(end) - Vec2::new(dir.x as f32, dir.y as f32) * arrow * 0.8;
            match edge.geometry.path {
                EdgePath::Line { start, end } => {
                    painter.line_segment([s(start), end_trim(end)], stroke);
                }
                EdgePath::Quadratic {
                    start,
                    control,
                    end,
                } => {
                    painter.add(QuadraticBezierShape::from_points_stroke(
                        [s(start), s(control), end_trim(end)],
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                }
                EdgePath::Cubic {
                    start,
                    control1,
                    control2,
                    end,
                } => {
                    painter.add(CubicBezierShape::from_points_stroke(
                        [s(start), s(control1), s(control2), end_trim(end)],
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                }
            }
        }
        arrow_head(
            painter,
            s(tip),
            Vec2::new(dir.x as f32, dir.y as f32),
            arrow,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_edge_label(
        &self,
        painter: &egui::Painter,
        origin: Pos2,
        edge: &SceneEdge,
        palette: &Palette,
        zoom: f32,
        active: bool,
        selected: bool,
    ) {
        let (w, h) = edge.label_size;
        let center = self.to_screen(origin, edge.geometry.label);
        let label_rect =
            Rect::from_center_size(center, Vec2::new(w as f32 * zoom, h as f32 * zoom));
        let border = if active {
            palette.accent_active
        } else if selected {
            palette.accent_selection
        } else {
            palette.border_subtle
        };
        painter.rect(
            label_rect,
            radius(6.0 * zoom),
            palette.bg_surface,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let lines: Vec<&str> = edge.label.split('\n').collect();
        let line_h = LABEL_LINE_HEIGHT as f32 * zoom;
        let top = center.y - line_h * (lines.len() as f32 - 1.0) / 2.0;
        for (i, line) in lines.iter().enumerate() {
            painter.text(
                Pos2::new(center.x, top + i as f32 * line_h),
                Align2::CENTER_CENTER,
                *line,
                mono_font(11.0 * zoom),
                palette.text_primary,
            );
        }
        if self.show_notes {
            if let Some(note) = edge.note.as_deref().filter(|n| !n.is_empty()) {
                painter.text(
                    Pos2::new(center.x, label_rect.bottom() + 9.0 * zoom),
                    Align2::CENTER_CENTER,
                    truncate(note, 22),
                    ui_font(9.0 * zoom),
                    palette.text_muted,
                );
            }
        }
        if let (true, Some(handle)) = (selected, edge.curve_handle()) {
            painter.circle(
                self.to_screen(origin, handle),
                lexomata_editor::scene::CURVE_HANDLE_RADIUS as f32 * zoom,
                palette.accent_selection,
                Stroke::new(1.5 * zoom, palette.bg_surface),
            );
        }
    }
}

/// Mismo tamaño de letra que `nodeFontSize` en GraphCanvas.tsx.
fn node_font_size(label: &str) -> f32 {
    match label.chars().count() {
        0..=4 => 12.0,
        5..=7 => 10.0,
        _ => 9.0,
    }
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() > max {
        let cut: String = text.chars().take(max - 1).collect();
        format!("{cut}…")
    } else {
        text.to_owned()
    }
}

fn arrow_head(painter: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let dir = if dir.length() > 0.0 {
        dir.normalized()
    } else {
        Vec2::X
    };
    let normal = Vec2::new(-dir.y, dir.x);
    let base = tip - dir * size;
    painter.add(Shape::convex_polygon(
        vec![tip, base + normal * size * 0.5, base - normal * size * 0.5],
        color,
        Stroke::NONE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use lexomata_core::model::MachineType;
    use lexomata_editor::ops::{add_state, add_transition, create_project};

    /// q0 en (0,0) y q1 en (200,0) con una arista q0→q1.
    fn setup() -> (Canvas, LexoProject) {
        let mut p = create_project(MachineType::Dfa, "t", "p", "2026-11-28T00:00:00Z");
        p.states[0].x = 0.0;
        p.states[0].y = 0.0;
        let b = add_state(&mut p, 200.0, 0.0);
        let a = p.states[0].id.clone();
        add_transition(&mut p, &a, &b, None);
        (Canvas::default(), p)
    }

    fn kind(d: &Drag) -> &'static str {
        match d {
            Drag::State { .. } => "state",
            Drag::Link { .. } => "link",
            Drag::Curve { .. } => "curve",
            Drag::Pan => "pan",
        }
    }

    #[test]
    fn arrastrar_el_trazo_o_la_etiqueta_de_una_arista_mueve_el_lienzo() {
        let (mut canvas, p) = setup();
        let edges = scene_edges(&p);
        let e = &edges[0];
        canvas.selection = Selection::Edge {
            from: e.from.clone(),
            to: e.to.clone(),
        };
        // Etiqueta y trazo: antes curvaban la arista.
        assert_eq!(
            kind(&canvas.pick_drag(&p, &edges, e.geometry.label, false)),
            "pan"
        );
        assert_eq!(
            kind(&canvas.pick_drag(&p, &edges, Point::new(60.0, e.geometry.label.y), false)),
            "pan"
        );
        // Solo el control de curvatura curva.
        let handle = e.curve_handle().unwrap();
        assert_eq!(kind(&canvas.pick_drag(&p, &edges, handle, false)), "curve");
    }

    #[test]
    fn el_control_solo_existe_con_la_arista_seleccionada() {
        let (canvas, p) = setup();
        let edges = scene_edges(&p);
        let handle = edges[0].curve_handle().unwrap();
        assert_eq!(kind(&canvas.pick_drag(&p, &edges, handle, false)), "pan");
    }

    #[test]
    fn espacio_o_boton_central_siempre_mueven_el_lienzo() {
        let (mut canvas, p) = setup();
        let edges = scene_edges(&p);
        let e = &edges[0];
        canvas.selection = Selection::Edge {
            from: e.from.clone(),
            to: e.to.clone(),
        };
        for world in [
            Point::new(0.0, 0.0),
            Point::new(NODE_RADIUS, 0.0),
            e.curve_handle().unwrap(),
        ] {
            assert_eq!(kind(&canvas.pick_drag(&p, &edges, world, true)), "pan");
        }
    }

    #[test]
    fn borde_enlaza_e_interior_mueve_el_estado() {
        let (canvas, p) = setup();
        let edges = scene_edges(&p);
        assert_eq!(
            kind(&canvas.pick_drag(&p, &edges, Point::new(0.0, 0.0), false)),
            "state"
        );
        assert_eq!(
            kind(&canvas.pick_drag(&p, &edges, Point::new(0.0, -NODE_RADIUS - 4.0), false)),
            "link"
        );
        assert_eq!(
            kind(&canvas.pick_drag(&p, &edges, Point::new(0.0, -NODE_RADIUS - 20.0), false)),
            "pan"
        );
    }
}
