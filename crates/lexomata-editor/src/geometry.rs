//! Geometría del lienzo, independiente del renderer. Port de `utils/geometry.ts`.
//!
//! React convierte [`EdgeGeometry`] en un `<path>` (ver [`EdgeGeometry::svg_path`]);
//! egui la dibuja con formas Bézier de `epaint`. Ambas usan las mismas coordenadas.

use crate::ops::js_round;
use lexomata_core::model::State;
use serde::{Deserialize, Serialize};

pub const NODE_RADIUS: f64 = 28.0;
pub const GRID_SIZE: f64 = 20.0;
pub const DEFAULT_BIDIRECTIONAL_OFFSET: f64 = 36.0;
pub const MIN_ZOOM: f64 = 0.25;
pub const MAX_ZOOM: f64 = 3.0;
pub const MAX_FIT_ZOOM: f64 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

/// Forma del trazo de una arista.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EdgePath {
    Line {
        start: Point,
        end: Point,
    },
    Quadratic {
        start: Point,
        control: Point,
        end: Point,
    },
    Cubic {
        start: Point,
        control1: Point,
        control2: Point,
        end: Point,
    },
}

/// Geometría completa de una arista.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EdgeGeometry {
    pub path: EdgePath,
    /// Centro de la etiqueta.
    pub label: Point,
    /// Punto de control para arrastrar la curvatura.
    pub control: Point,
    pub self_loop: bool,
}

impl EdgeGeometry {
    /// Atributo `d` SVG, idéntico al que generaba `geometry.ts`.
    pub fn svg_path(&self) -> String {
        match self.path {
            EdgePath::Line { start, end } => {
                format!("M {} {} L {} {}", start.x, start.y, end.x, end.y)
            }
            EdgePath::Quadratic {
                start,
                control,
                end,
            } => format!(
                "M {} {} Q {} {} {} {}",
                start.x, start.y, control.x, control.y, end.x, end.y
            ),
            EdgePath::Cubic {
                start,
                control1,
                control2,
                end,
            } => format!(
                "M {} {} C {} {} {} {} {} {}",
                start.x, start.y, control1.x, control1.y, control2.x, control2.y, end.x, end.y
            ),
        }
    }

    /// Punto final y dirección de llegada (para dibujar la punta de flecha).
    pub fn arrow(&self) -> (Point, Point) {
        let (from, tip) = match self.path {
            EdgePath::Line { start, end } => (start, end),
            EdgePath::Quadratic { control, end, .. } => (control, end),
            EdgePath::Cubic { control2, end, .. } => (control2, end),
        };
        (tip, unit(from, tip))
    }

    /// Muestrea el trazo en `segments + 1` puntos (hit-testing y renderers simples).
    pub fn sample(&self, segments: usize) -> Vec<Point> {
        let segments = segments.max(1);
        (0..=segments)
            .map(|i| {
                let t = i as f64 / segments as f64;
                match self.path {
                    EdgePath::Line { start, end } => lerp(start, end, t),
                    EdgePath::Quadratic {
                        start,
                        control,
                        end,
                    } => quadratic_point(start, control, end, t),
                    EdgePath::Cubic {
                        start,
                        control1,
                        control2,
                        end,
                    } => cubic_point(start, control1, control2, end, t),
                }
            })
            .collect()
    }

    /// Distancia mínima de `point` al trazo.
    pub fn distance_to(&self, point: Point) -> f64 {
        let samples = self.sample(24);
        samples
            .windows(2)
            .map(|pair| distance_to_segment(point, pair[0], pair[1]))
            .fold(f64::INFINITY, f64::min)
    }
}

pub fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

pub fn snap_to_grid(value: f64, grid: f64) -> f64 {
    js_round(value / grid) * grid
}

fn unit(from: Point, to: Point) -> Point {
    let length = distance(from, to);
    if length == 0.0 {
        return Point::default();
    }
    Point::new((to.x - from.x) / length, (to.y - from.y) / length)
}

fn along(from: Point, direction: Point, amount: f64) -> Point {
    Point::new(from.x + direction.x * amount, from.y + direction.y * amount)
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn quadratic_point(p0: Point, control: Point, p1: Point, t: f64) -> Point {
    let inv = 1.0 - t;
    Point::new(
        inv * inv * p0.x + 2.0 * inv * t * control.x + t * t * p1.x,
        inv * inv * p0.y + 2.0 * inv * t * control.y + t * t * p1.y,
    )
}

fn cubic_point(p0: Point, c1: Point, c2: Point, p1: Point, t: f64) -> Point {
    let inv = 1.0 - t;
    let a = inv * inv * inv;
    let b = 3.0 * inv * inv * t;
    let c = 3.0 * inv * t * t;
    let d = t * t * t;
    Point::new(
        a * p0.x + b * c1.x + c * c2.x + d * p1.x,
        a * p0.y + b * c1.y + c * c2.y + d * p1.y,
    )
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let ab = Point::new(b.x - a.x, b.y - a.y);
    let len2 = ab.x * ab.x + ab.y * ab.y;
    if len2 == 0.0 {
        return distance(p, a);
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / len2).clamp(0.0, 1.0);
    distance(p, lerp(a, b, t))
}

fn center(state: &State) -> Point {
    Point::new(state.x, state.y)
}

/// Distancia mínima entre el centro de un estado ajeno y una arista que lo esquiva.
pub const EDGE_NODE_CLEARANCE: f64 = NODE_RADIUS + 24.0;

/// Curvatura automática para que una arista recta no atraviese otros estados.
///
/// Devuelve `None` si el segmento entre centros no pasa cerca de ningún estado.
/// Si hay que curvar, elige el lado que necesita menos curvatura; en empate,
/// el de abajo, porque los lazos se dibujan encima de los nodos. Con arista
/// inversa conserva su lado (`+`) para no cruzarse con ella.
fn auto_curve_offset(from: &State, to: &State, has_reverse: bool, states: &[State]) -> Option<f64> {
    let start = center(from);
    let end = center(to);
    let length = distance(start, end);
    if length == 0.0 {
        return None;
    }
    let direction = unit(start, end);
    let normal = Point::new(-direction.y, direction.x);
    let mut hit = false;
    let mut need_plus: f64 = 0.0;
    let mut need_minus: f64 = 0.0;
    for state in states {
        if state.id == from.id || state.id == to.id {
            continue;
        }
        let v = Point::new(state.x - start.x, state.y - start.y);
        let along = (v.x * direction.x + v.y * direction.y) / length;
        let perp = v.x * normal.x + v.y * normal.y;
        if along <= 0.0 || along >= 1.0 || perp.abs() >= EDGE_NODE_CLEARANCE {
            continue;
        }
        hit = true;
        // Una cuadrática con control en `mid + normal * m` se separa
        // `2t(1-t) * m` de la recta en el parámetro t.
        let k = (2.0 * along * (1.0 - along)).max(0.1);
        need_plus = need_plus.max((EDGE_NODE_CLEARANCE + perp) / k);
        need_minus = need_minus.max((EDGE_NODE_CLEARANCE - perp) / k);
    }
    if !hit {
        return None;
    }
    if has_reverse {
        return Some(need_plus.max(DEFAULT_BIDIRECTIONAL_OFFSET));
    }
    let plus_is_down = normal.y > 0.0;
    let use_plus = if (need_plus - need_minus).abs() < 1e-9 {
        plus_is_down || normal.y == 0.0
    } else {
        need_plus < need_minus
    };
    Some(if use_plus { need_plus } else { -need_minus })
}

/// Geometría de una arista con recorte exacto en el borde de los nodos.
///
/// `has_reverse`: existe una arista en sentido contrario (se curva por defecto).
pub fn edge_geometry(
    from: &State,
    to: &State,
    curve_offset: f64,
    has_reverse: bool,
) -> EdgeGeometry {
    edge_geometry_routed(from, to, curve_offset, has_reverse, &[])
}

/// Como [`edge_geometry`], pero si la curvatura es automática (`curve_offset == 0`)
/// curva la arista para que no atraviese ninguno de `states`.
pub fn edge_geometry_routed(
    from: &State,
    to: &State,
    curve_offset: f64,
    has_reverse: bool,
    states: &[State],
) -> EdgeGeometry {
    if from.id == to.id {
        return self_loop_geometry(from, curve_offset);
    }

    let start = center(from);
    let end = center(to);
    let direction = unit(start, end);
    let normal = Point::new(-direction.y, direction.x);
    let midpoint = Point::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);
    let trim = NODE_RADIUS + 2.0;

    let mut offset = curve_offset;
    if offset == 0.0 {
        if let Some(auto) = auto_curve_offset(from, to, has_reverse, states) {
            offset = auto;
        } else if has_reverse {
            offset = DEFAULT_BIDIRECTIONAL_OFFSET;
        }
    }

    if offset == 0.0 {
        let trimmed_start = along(start, direction, trim);
        let trimmed_end = along(end, Point::new(-direction.x, -direction.y), trim);
        return EdgeGeometry {
            path: EdgePath::Line {
                start: trimmed_start,
                end: trimmed_end,
            },
            label: midpoint,
            control: midpoint,
            self_loop: false,
        };
    }

    let control = Point::new(
        midpoint.x + normal.x * offset,
        midpoint.y + normal.y * offset,
    );
    let start_direction = unit(start, control);
    let end_direction = unit(control, end);
    let trimmed_start = along(start, start_direction, trim);
    let trimmed_end = along(end, Point::new(-end_direction.x, -end_direction.y), trim);

    EdgeGeometry {
        path: EdgePath::Quadratic {
            start: trimmed_start,
            control,
            end: trimmed_end,
        },
        label: quadratic_point(trimmed_start, control, trimmed_end, 0.5),
        control,
        self_loop: false,
    }
}

fn self_loop_geometry(state: &State, curve_offset: f64) -> EdgeGeometry {
    let c = center(state);
    let spread = if curve_offset == 0.0 {
        0.0
    } else {
        curve_offset.clamp(-60.0, 60.0)
    };
    let start_angle = (-125.0 + spread) * std::f64::consts::PI / 180.0;
    let end_angle = (-55.0 + spread) * std::f64::consts::PI / 180.0;

    let start = Point::new(
        c.x + start_angle.cos() * NODE_RADIUS,
        c.y + start_angle.sin() * NODE_RADIUS,
    );
    let end = Point::new(
        c.x + end_angle.cos() * NODE_RADIUS,
        c.y + end_angle.sin() * NODE_RADIUS,
    );
    let lift = 78.0 + curve_offset.abs() * 0.25;
    let shift = curve_offset * 0.25;

    EdgeGeometry {
        path: EdgePath::Cubic {
            start,
            control1: Point::new(c.x - 46.0 + shift, c.y - lift),
            control2: Point::new(c.x + 46.0 + shift, c.y - lift),
            end,
        },
        label: Point::new(c.x + shift, c.y - lift + 4.0),
        control: Point::new(c.x + shift, c.y - lift),
        self_loop: true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Caja que contiene todos los estados con margen para etiquetas y lazos.
pub fn graph_bounds(states: &[State]) -> Bounds {
    if states.is_empty() {
        return Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 800.0,
            max_y: 600.0,
        };
    }
    let fold = |pick: fn(&State) -> f64, init: f64, f: fn(f64, f64) -> f64| {
        states.iter().map(pick).fold(init, f)
    };
    Bounds {
        min_x: fold(|s| s.x, f64::INFINITY, f64::min) - NODE_RADIUS - 80.0,
        min_y: fold(|s| s.y, f64::INFINITY, f64::min) - NODE_RADIUS - 100.0,
        max_x: fold(|s| s.x, f64::NEG_INFINITY, f64::max) + NODE_RADIUS + 80.0,
        max_y: fold(|s| s.y, f64::NEG_INFINITY, f64::max) + NODE_RADIUS + 80.0,
    }
}

/// Cámara: esquina superior izquierda visible en coordenadas de mundo + zoom.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Camera {
    pub fn screen_to_world(&self, screen: Point) -> Point {
        Point::new(screen.x / self.zoom + self.x, screen.y / self.zoom + self.y)
    }

    pub fn world_to_screen(&self, world: Point) -> Point {
        Point::new(
            (world.x - self.x) * self.zoom,
            (world.y - self.y) * self.zoom,
        )
    }

    /// Zoom manteniendo fijo el punto de pantalla `anchor`.
    pub fn zoom_at(&mut self, anchor: Point, zoom: f64) {
        let before = self.screen_to_world(anchor);
        self.zoom = clamp_zoom(zoom);
        let after = self.screen_to_world(anchor);
        self.x += before.x - after.x;
        self.y += before.y - after.y;
    }
}

/// Cámara que encaja el grafo en un área visible de `width × height` px.
pub fn fit_camera(states: &[State], width: f64, height: f64) -> Camera {
    let bounds = graph_bounds(states);
    let graph_width = (bounds.max_x - bounds.min_x).max(1.0);
    let graph_height = (bounds.max_y - bounds.min_y).max(1.0);
    let zoom = (width / graph_width)
        .min(height / graph_height)
        .clamp(MIN_ZOOM, MAX_FIT_ZOOM);
    Camera {
        x: bounds.min_x - (width / zoom - graph_width) / 2.0,
        y: bounds.min_y - (height / zoom - graph_height) / 2.0,
        zoom,
    }
}

pub fn clamp_zoom(zoom: f64) -> f64 {
    zoom.clamp(MIN_ZOOM, MAX_ZOOM)
}

/// Curvatura máxima al arrastrar el punto de control de una arista.
pub const MAX_CURVE_OFFSET: f64 = 140.0;

/// `curveOffset` resultante de arrastrar la arista `from → to` hasta `pointer`
/// (proyección sobre la normal, redondeada y limitada, como `GraphCanvas.tsx`).
pub fn curve_offset_from_drag(from: Point, to: Point, pointer: Point) -> f64 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let len = dx.hypot(dy);
    let len = if len == 0.0 { 1.0 } else { len };
    let mid = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    let signed = (pointer.x - mid.x) * (-dy / len) + (pointer.y - mid.y) * (dx / len);
    js_round(signed).clamp(-MAX_CURVE_OFFSET, MAX_CURVE_OFFSET)
}

/// Estado bajo el punto (el último dibujado gana, igual que en SVG).
pub fn hit_state(states: &[State], world: Point) -> Option<&State> {
    states
        .iter()
        .rev()
        .find(|s| distance(center(s), world) <= NODE_RADIUS)
}

/// Grosor (hacia fuera) del aro de enlace alrededor de cada estado.
pub const LINK_RING_OUTER: f64 = 8.0;
/// Cuánto entra el aro de enlace dentro del círculo del estado.
pub const LINK_RING_INNER: f64 = 4.0;

/// Estado cuyo borde está bajo el puntero: desde ahí, arrastrar crea una
/// transición sin cambiar de herramienta. El interior sigue moviendo el estado.
pub fn hit_link_ring(states: &[State], world: Point) -> Option<&State> {
    states.iter().rev().find(|s| {
        let d = distance(center(s), world);
        (NODE_RADIUS - LINK_RING_INNER..=NODE_RADIUS + LINK_RING_OUTER).contains(&d)
    })
}

/// Estado sobre el que se suelta un enlace (con el aro incluido, más tolerante).
pub fn hit_link_target(states: &[State], world: Point) -> Option<&State> {
    states
        .iter()
        .rev()
        .find(|s| distance(center(s), world) <= NODE_RADIUS + LINK_RING_OUTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(id: &str, x: f64, y: f64) -> State {
        State {
            id: id.into(),
            label: id.into(),
            x,
            y,
            is_initial: false,
            is_accepting: false,
            comment: None,
        }
    }

    #[test]
    fn straight_edge_is_trimmed_at_node_border() {
        let g = edge_geometry(&state("a", 0.0, 0.0), &state("b", 200.0, 0.0), 0.0, false);
        assert_eq!(g.svg_path(), "M 30 0 L 170 0");
        assert_eq!(g.label, Point::new(100.0, 0.0));
    }

    #[test]
    fn reverse_edges_curve_by_default() {
        let g = edge_geometry(&state("a", 0.0, 0.0), &state("b", 200.0, 0.0), 0.0, true);
        assert!(matches!(g.path, EdgePath::Quadratic { .. }));
        assert_eq!(g.control, Point::new(100.0, 36.0));
    }

    #[test]
    fn self_loop_is_cubic_above_node() {
        let g = edge_geometry(
            &state("a", 100.0, 100.0),
            &state("a", 100.0, 100.0),
            0.0,
            false,
        );
        assert!(g.self_loop);
        assert_eq!(g.control, Point::new(100.0, 22.0));
    }

    #[test]
    fn snap_matches_js_math_round() {
        assert_eq!(snap_to_grid(29.0, 20.0), 20.0);
        assert_eq!(snap_to_grid(30.0, 20.0), 40.0);
        assert_eq!(snap_to_grid(-30.0, 20.0), -20.0);
    }

    #[test]
    fn zoom_at_keeps_anchor_fixed() {
        let mut camera = Camera::default();
        let anchor = Point::new(400.0, 300.0);
        let before = camera.screen_to_world(anchor);
        camera.zoom_at(anchor, 2.0);
        let after = camera.screen_to_world(anchor);
        assert!((before.x - after.x).abs() < 1e-9 && (before.y - after.y).abs() < 1e-9);
    }

    #[test]
    fn straight_edge_through_a_state_curves_around_it() {
        let a = state("a", 0.0, 0.0);
        let b = state("b", 200.0, 0.0);
        let c = state("c", 400.0, 0.0);
        let states = [a.clone(), b.clone(), c.clone()];
        // c -> a pasa por b: se curva hacia abajo (los lazos ocupan arriba).
        let g = edge_geometry_routed(&c, &a, 0.0, false, &states);
        assert!(matches!(g.path, EdgePath::Quadratic { .. }));
        assert!(g.label.y >= EDGE_NODE_CLEARANCE - 1e-9);
        assert!((g.label.x - 200.0).abs() < 1e-9);
        let samples = g.sample(64);
        let closest = samples
            .iter()
            .map(|p| distance(*p, Point::new(200.0, 0.0)))
            .fold(f64::INFINITY, f64::min);
        assert!(closest >= EDGE_NODE_CLEARANCE - 1e-6, "closest = {closest}");
    }

    #[test]
    fn routing_keeps_clear_edges_and_manual_curves() {
        let a = state("a", 0.0, 0.0);
        let b = state("b", 200.0, 0.0);
        let far = state("far", 100.0, 300.0);
        let states = [a.clone(), b.clone(), far];
        assert_eq!(
            edge_geometry_routed(&a, &b, 0.0, false, &states),
            edge_geometry(&a, &b, 0.0, false)
        );
        let blocked = [a.clone(), b.clone(), state("m", 100.0, 0.0)];
        assert_eq!(
            edge_geometry_routed(&a, &b, 20.0, false, &blocked),
            edge_geometry(&a, &b, 20.0, false)
        );
    }

    #[test]
    fn routing_with_reverse_keeps_its_side() {
        let a = state("a", 0.0, 0.0);
        let b = state("b", 200.0, 0.0);
        let m = state("m", 100.0, 10.0);
        let g = edge_geometry_routed(&a, &b, 0.0, true, &[a.clone(), b.clone(), m]);
        // a -> b: normal (0, 1), lado + hacia abajo, al menos el offset por defecto.
        assert!(g.control.y >= DEFAULT_BIDIRECTIONAL_OFFSET);
    }

    #[test]
    fn link_ring_is_the_border_band() {
        let states = [state("a", 0.0, 0.0)];
        assert!(hit_link_ring(&states, Point::new(0.0, 0.0)).is_none());
        assert!(hit_link_ring(&states, Point::new(NODE_RADIUS - 2.0, 0.0)).is_some());
        assert!(hit_link_ring(&states, Point::new(NODE_RADIUS + 6.0, 0.0)).is_some());
        assert!(hit_link_ring(&states, Point::new(NODE_RADIUS + 12.0, 0.0)).is_none());
        assert!(hit_link_target(&states, Point::new(5.0, 5.0)).is_some());
    }

    #[test]
    fn edge_hit_testing() {
        let g = edge_geometry(&state("a", 0.0, 0.0), &state("b", 200.0, 0.0), 0.0, false);
        assert!(g.distance_to(Point::new(100.0, 4.0)) < 5.0);
        assert!(g.distance_to(Point::new(100.0, 40.0)) > 30.0);
    }
}
