//! Auto-layout determinista. Port de `utils/layout.ts`.

use lexomata_core::model::LexoProject;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};

const COLUMN_GAP: f64 = 220.0;
const ROW_GAP: f64 = 150.0;
const ORIGIN_X: f64 = 160.0;
const ORIGIN_Y: f64 = 160.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutStrategy {
    /// Por niveles BFS desde el estado inicial.
    Layered,
    Circular,
}

/// Reubica los estados. Devuelve `true` si había estados.
pub fn layout_states(project: &mut LexoProject, strategy: LayoutStrategy) -> bool {
    if project.states.is_empty() {
        return false;
    }
    let positions = match strategy {
        LayoutStrategy::Circular => circular(project),
        LayoutStrategy::Layered => layered(project),
    };
    for state in &mut project.states {
        if let Some(&(x, y)) = positions.get(&state.id) {
            state.x = x;
            state.y = y;
        }
    }
    true
}

fn layered(project: &LexoProject) -> HashMap<String, (f64, f64)> {
    let mut adjacency: HashMap<&str, Vec<&str>> = project
        .states
        .iter()
        .map(|s| (s.id.as_str(), Vec::new()))
        .collect();
    for t in &project.transitions {
        if let Some(targets) = adjacency.get_mut(t.from.as_str()) {
            targets.push(t.to.as_str());
        }
    }
    for targets in adjacency.values_mut() {
        targets.sort_unstable();
    }

    let initial = project
        .states
        .iter()
        .find(|s| s.is_initial)
        .or(project.states.first());
    let mut levels: HashMap<&str, usize> = HashMap::new();
    let mut queue = VecDeque::new();
    if let Some(initial) = initial {
        levels.insert(initial.id.as_str(), 0);
        queue.push_back(initial.id.as_str());
    }
    while let Some(current) = queue.pop_front() {
        let level = levels.get(current).copied().unwrap_or(0);
        for &target in adjacency.get(current).map(Vec::as_slice).unwrap_or(&[]) {
            if !levels.contains_key(target) {
                levels.insert(target, level + 1);
                queue.push_back(target);
            }
        }
    }

    let mut max_level = levels.values().copied().max().unwrap_or(0);
    for state in &project.states {
        if !levels.contains_key(state.id.as_str()) {
            max_level += 1;
            levels.insert(state.id.as_str(), max_level);
        }
    }

    let mut by_level: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for state in &project.states {
        let level = levels.get(state.id.as_str()).copied().unwrap_or(0);
        by_level.entry(level).or_default().push(state.id.as_str());
    }

    let mut positions = HashMap::new();
    for (level, mut ids) in by_level {
        ids.sort_unstable();
        let offset = (ids.len() as f64 - 1.0) * ROW_GAP / 2.0;
        for (index, id) in ids.into_iter().enumerate() {
            positions.insert(
                id.to_owned(),
                (
                    ORIGIN_X + level as f64 * COLUMN_GAP,
                    ORIGIN_Y + offset + index as f64 * ROW_GAP,
                ),
            );
        }
    }
    positions
}

fn circular(project: &LexoProject) -> HashMap<String, (f64, f64)> {
    let count = project.states.len();
    let radius = (count as f64 * 42.0).max(180.0);
    let (cx, cy) = (460.0, 360.0);
    let start = -std::f64::consts::FRAC_PI_2;
    project
        .states
        .iter()
        .enumerate()
        .map(|(index, state)| {
            let angle = start + (index as f64 / count.max(1) as f64) * std::f64::consts::TAU;
            (
                state.id.clone(),
                (
                    crate::ops::js_round(cx + angle.cos() * radius),
                    crate::ops::js_round(cy + angle.sin() * radius),
                ),
            )
        })
        .collect()
}
