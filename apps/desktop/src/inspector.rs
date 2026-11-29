//! Inspector lateral: mismas pestañas, secciones y textos que `Inspector.tsx`
//! (Propiedades, Tabla δ, Formal, Lotes). Pestañas y textos: design/ui.toml.

use crate::canvas::{Command, Selection};
use crate::clock::now_ms;
use crate::icons;
use crate::theme::{alpha, bold_font, mono_font, radius, ui_font, Palette};
use crate::widgets::{self, card, field_label, section_title, Btn};
use eframe::egui::{self, Color32, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use lexomata_core::automata::{batch_run, FaVerdict};
use lexomata_core::formal::{get_formal_definition, FormalDefinition};
use lexomata_core::model::{
    ExpectedVerdict, LexoProject, MachineType, TapeMove, TestCase, TmOperation, TransitionRule,
};
use lexomata_core::turing::{tm_batch_run, TmStatus};
use lexomata_core::validation::ValidationReport;
use lexomata_design as design;
use lexomata_design::ui::{self as dui, strings as s};
use lexomata_editor::actions::{StatePatch, TransitionPatch};
use lexomata_editor::labels::{rule_symbol_label, ui_alphabet};
use lexomata_editor::Action;
use lexomata_editor::EdgeRef;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Properties,
    Delta,
    Formal,
    Batch,
}

impl Tab {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "properties" => Some(Self::Properties),
            "delta" => Some(Self::Delta),
            "formal" => Some(Self::Formal),
            "batch" => Some(Self::Batch),
            _ => None,
        }
    }

    /// Alt+1..4, en el orden de design/ui.toml.
    pub fn by_index(index: usize) -> Option<Self> {
        dui::INSPECTOR_TABS
            .get(index)
            .and_then(|item| Self::from_id(item.id))
    }
}

/// Lo que el inspector pide a la aplicación.
pub enum Edit {
    Command(Command),
    Coalesced { key: String, action: Action },
    Select(Selection),
    FocusState(String),
    Close,
    Notify(String),
}

fn apply(action: Action) -> Edit {
    Edit::Command(Command::Apply {
        action,
        select_created: false,
    })
}

fn coalesced(key: impl Into<String>, action: Action) -> Edit {
    Edit::Coalesced {
        key: key.into(),
        action,
    }
}

struct BatchRow {
    input: String,
    expected: ExpectedVerdict,
    actual: &'static str,
    steps: u32,
    passed: bool,
}

pub struct InspectorState {
    pub tab: Tab,
    pub width: f32,
    latex: bool,
    copied_at: Option<u64>,
    formal: Option<(String, Result<FormalDefinition, String>)>,
    batch_rows: Vec<BatchRow>,
    batch_error: Option<String>,
    batch_signature: String,
    bulk_open: bool,
    bulk_text: String,
    selected_rules: Vec<String>,
    drafts: HashMap<&'static str, String>,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            tab: Tab::Properties,
            width: lexomata_design::INSPECTOR_WIDTH,
            latex: false,
            copied_at: None,
            formal: None,
            batch_rows: Vec::new(),
            batch_error: None,
            batch_signature: String::new(),
            bulk_open: false,
            bulk_text: String::new(),
            selected_rules: Vec::new(),
            drafts: HashMap::new(),
        }
    }
}

pub fn machine_type_label(machine_type: MachineType) -> &'static str {
    match machine_type {
        MachineType::Dfa => "AF (AFD)",
        MachineType::Nfa | MachineType::NfaEpsilon => "AF (AFN)",
        _ => "MT",
    }
}

fn state_label(project: &LexoProject, id: &str) -> String {
    project
        .state(id)
        .map(|s| s.label.clone())
        .unwrap_or_else(|| id.to_owned())
}

pub fn show(
    ui: &mut Ui,
    st: &mut InspectorState,
    project: &LexoProject,
    selection: &Selection,
    report: &ValidationReport,
    p: &Palette,
) -> Vec<Edit> {
    let mut edits = Vec::new();
    // Cabecera: pestañas + "Ocultar".
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            // La X se coloca primero (a la derecha) para que las pestañas usen solo el resto.
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let hide = Btn::new(p)
                        .icon(icons::by_name("x"))
                        .icon_size(14.0)
                        .colors(p.text_secondary, Color32::TRANSPARENT)
                        .tooltip("Ocultar inspector")
                        .show(ui);
                    if hide.clicked() {
                        edits.push(Edit::Close);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 1.0;
                        // Como `@[21rem]:inline` en la web: con el ancho por defecto todas
                        // llevan texto; si no caben, solo la activa.
                        let labels = ui.available_width() >= 306.0;
                        for item in dui::INSPECTOR_TABS {
                            let Some(tab) = Tab::from_id(item.id) else {
                                continue;
                            };
                            let active = st.tab == tab;
                            let mut btn = Btn::new(p)
                                .icon(icons::by_name(item.icon))
                                .icon_size(13.0)
                                .font(ui_font(design::TEXT_META))
                                .tooltip(item.label);
                            if labels || active {
                                btn = btn.text(item.label);
                            }
                            if active {
                                btn = btn
                                    .colors(p.accent_selection, p.accent_selection_soft)
                                    .hover(Some(p.accent_selection), Some(p.accent_selection_soft));
                            }
                            if btn.show(ui).clicked() {
                                st.tab = tab;
                            }
                        }
                    });
                });
            });
        });
    let rect = ui.max_rect();
    ui.painter().hline(
        rect.x_range(),
        ui.cursor().top(),
        Stroke::new(1.0, p.border_subtle),
    );
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    match st.tab {
                        Tab::Properties => {
                            properties(ui, st, project, selection, report, p, &mut edits)
                        }
                        Tab::Delta => delta(ui, project, p, &mut edits),
                        Tab::Formal => formal(ui, st, project, p),
                        Tab::Batch => batch(ui, st, project, p, &mut edits),
                    }
                });
        });
    edits
}

// ---------------------------------------------------------------- Propiedades

fn properties(
    ui: &mut Ui,
    st: &mut InspectorState,
    project: &LexoProject,
    selection: &Selection,
    report: &ValidationReport,
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    match selection {
        Selection::State(id) => {
            if let Some(state) = project.state(id) {
                section_title(ui, p, s::SECTION_STATE, Some(&state.id));
                field_label(ui, p, s::FIELD_LABEL);
                let mut label = state.label.clone();
                let width = ui.available_width();
                if widgets::text_field(ui, ("state-label", id), &mut label, true, width, "")
                    .changed()
                    && !label.is_empty()
                {
                    edits.push(coalesced(
                        format!("state-label-{id}"),
                        Action::UpdateState {
                            id: id.clone(),
                            patch: StatePatch {
                                label: Some(label),
                                ..Default::default()
                            },
                        },
                    ));
                }
                ui.columns(2, |cols| {
                    if toggle(&mut cols[0], p, s::FIELD_INITIAL, state.is_initial).clicked() {
                        edits.push(apply(Action::ToggleInitial { id: id.clone() }));
                    }
                    if toggle(&mut cols[1], p, s::FIELD_ACCEPTING, state.is_accepting).clicked() {
                        edits.push(apply(Action::ToggleAccepting { id: id.clone() }));
                    }
                });
                field_label(ui, p, s::FIELD_NOTE);
                let mut comment = state.comment.clone().unwrap_or_default();
                let response = ui.add(
                    egui::TextEdit::multiline(&mut comment)
                        .id_salt(("state-note", id))
                        .font(ui_font(design::TEXT_META))
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 6)),
                );
                if response.changed() {
                    edits.push(coalesced(
                        format!("state-note-{id}"),
                        Action::UpdateState {
                            id: id.clone(),
                            patch: StatePatch {
                                comment: Some(comment),
                                ..Default::default()
                            },
                        },
                    ));
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::outline_button(ui, p, None, s::ACTION_CENTER).clicked() {
                        edits.push(Edit::FocusState(id.clone()));
                    }
                    if widgets::danger_button(ui, p, s::ACTION_DELETE).clicked() {
                        edits.push(apply(Action::RemoveStates {
                            ids: vec![id.clone()],
                        }));
                        edits.push(Edit::Select(Selection::None));
                    }
                });
                return;
            }
        }
        Selection::Edge { from, to } => {
            if project
                .transitions
                .iter()
                .any(|t| &t.from == from && &t.to == to)
            {
                edge(ui, st, project, from, to, p, edits);
                return;
            }
        }
        Selection::Edges(selected) => {
            edges(ui, project, selected, p, edits);
            return;
        }
        Selection::None => {}
    }
    project_section(ui, st, project, report, p, edits);
}

/// Varias aristas elegidas con Ctrl+clic (panel `selection.kind === 'edges'` de la web).
fn edges(
    ui: &mut Ui,
    project: &LexoProject,
    selected: &[EdgeRef],
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    let alive: Vec<EdgeRef> = selected
        .iter()
        .filter(|e| {
            project
                .transitions
                .iter()
                .any(|t| t.from == e.from && t.to == e.to)
        })
        .cloned()
        .collect();
    let in_selection = |t: &&lexomata_core::model::Transition| {
        alive.iter().any(|e| e.from == t.from && e.to == t.to)
    };
    let rule_ids: Vec<String> = project
        .transitions
        .iter()
        .filter(in_selection)
        .map(|t| t.id.clone())
        .collect();
    let invertible = alive.iter().any(|e| e.from != e.to);
    section_title(
        ui,
        p,
        s::SECTION_EDGES,
        Some(&format!(
            "{} aristas · {} reglas",
            alive.len(),
            rule_ids.len()
        )),
    );
    ui.label(
        RichText::new(s::EDGES_HINT)
            .font(ui_font(design::TEXT_META))
            .color(p.text_secondary),
    );
    for edge in &alive {
        let mut text = format!(
            "{} → {}",
            state_label(project, &edge.from),
            state_label(project, &edge.to)
        );
        if edge.from == edge.to {
            text.push_str("  (lazo)");
        }
        let row = Btn::new(p)
            .text(&text)
            .font(mono_font(design::TEXT_META))
            .border(p.border_subtle)
            .full_width()
            .show(ui)
            .on_hover_text("Editar solo esta arista");
        if row.clicked() {
            edits.push(Edit::Select(Selection::Edge {
                from: edge.from.clone(),
                to: edge.to.clone(),
            }));
        }
    }
    ui.columns(2, |cols| {
        let invert = Btn::new(p)
            .icon(icons::ARROW_LEFT_RIGHT)
            .icon_size(12.0)
            .text(s::ACTION_INVERT_EDGES)
            .colors(p.accent_selection, Color32::TRANSPARENT)
            .hover(Some(p.accent_selection), Some(p.accent_selection_soft))
            .border(alpha(p.accent_selection, 0.5))
            .full_width()
            .enabled(invertible)
            .show(&mut cols[0]);
        if invert.clicked() {
            let current = Selection::Edges(alive.clone());
            edits.push(apply(Action::InvertEdgeGroups {
                edges: alive.clone(),
            }));
            edits.push(Edit::Select(current.inverted()));
        }
        let delete = Btn::new(p)
            .icon(icons::TRASH_2)
            .icon_size(12.0)
            .text(s::ACTION_DELETE)
            .colors(p.accent_reject, Color32::TRANSPARENT)
            .hover(Some(p.accent_reject), Some(p.accent_reject_soft))
            .border(alpha(p.accent_reject, 0.4))
            .full_width()
            .show(&mut cols[1]);
        if delete.clicked() {
            edits.push(apply(Action::RemoveTransitions {
                ids: rule_ids.clone(),
            }));
            edits.push(Edit::Select(Selection::None));
        }
    });
}

/// `Toggle` de la web: caja con texto a la izquierda y casilla a la derecha.
fn toggle(ui: &mut Ui, p: &Palette, label: &str, checked: bool) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    let painter = ui.painter();
    painter.rect(
        rect,
        radius(lexomata_design::RADIUS_SM),
        p.bg_surface_elevated,
        Stroke::new(
            1.0,
            if response.hovered() {
                p.border_strong
            } else {
                p.border_subtle
            },
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.left_center() + Vec2::new(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        ui_font(design::TEXT_META),
        p.text_primary,
    );
    let check = egui::Rect::from_center_size(
        rect.right_center() - Vec2::new(15.0, 0.0),
        Vec2::splat(14.0),
    );
    if checked {
        painter.rect_filled(check, radius(3.0), p.accent_selection);
        painter.text(
            check.center(),
            egui::Align2::CENTER_CENTER,
            icons::CHECK,
            ui_font(design::TEXT_META),
            Color32::WHITE,
        );
    } else {
        painter.rect(
            check,
            radius(3.0),
            p.bg_surface,
            Stroke::new(1.0, p.border_strong),
            StrokeKind::Inside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn edge(
    ui: &mut Ui,
    st: &mut InspectorState,
    project: &LexoProject,
    from: &str,
    to: &str,
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    let group: Vec<_> = project
        .transitions
        .iter()
        .filter(|t| t.from == from && t.to == to)
        .collect();
    let self_loop = from == to;
    st.selected_rules
        .retain(|id| group.iter().any(|t| &t.id == id));
    section_title(
        ui,
        p,
        "Transición",
        Some(&format!("{} regla(s)", group.len())),
    );
    card(p.bg_surface_elevated, p.border_subtle).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(format!(
                "{} → {}",
                state_label(project, from),
                state_label(project, to)
            ))
            .font(mono_font(design::TEXT_META))
            .color(p.text_primary),
        );
    });
    if !st.selected_rules.is_empty() {
        card(p.accent_selection_soft, alpha(p.accent_selection, 0.4)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} seleccionada(s)", st.selected_rules.len()))
                        .color(p.text_primary)
                        .font(ui_font(design::TEXT_META)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if Btn::new(p).text("Limpiar").height(24.0).show(ui).clicked() {
                        st.selected_rules.clear();
                    }
                    let invert = Btn::new(p)
                        .icon(icons::ARROW_LEFT_RIGHT)
                        .icon_size(12.0)
                        .text(s::ACTION_INVERT)
                        .height(24.0)
                        .colors(p.accent_selection, p.bg_surface)
                        .border(alpha(p.accent_selection, 0.5))
                        .enabled(!self_loop)
                        .show(ui);
                    if invert.clicked() {
                        let ids = std::mem::take(&mut st.selected_rules);
                        if ids.len() >= group.len() {
                            edits.push(Edit::Select(Selection::Edge {
                                from: to.to_owned(),
                                to: from.to_owned(),
                            }));
                        }
                        edits.push(apply(Action::InvertTransitions { ids }));
                    }
                });
            });
        });
    } else if group.len() > 1 && !self_loop {
        ui.label(
            RichText::new("Ctrl+clic en las reglas para seleccionar varias e invertirlas juntas.")
                .font(ui_font(design::TEXT_META))
                .color(p.text_muted),
        );
    }
    for t in &group {
        let selected = st.selected_rules.contains(&t.id);
        let (fill, border) = if selected {
            (p.accent_selection_soft, p.accent_selection)
        } else {
            (p.bg_surface_elevated, p.border_subtle)
        };
        let row = egui::Frame::new()
            .fill(fill)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(radius(lexomata_design::RADIUS_SM))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    rule_editor(ui, project, t, p, edits);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let delete = Btn::new(p)
                            .icon(icons::TRASH_2)
                            .icon_size(13.0)
                            .height(24.0)
                            .min_width(24.0)
                            .colors(p.text_muted, Color32::TRANSPARENT)
                            .hover(Some(p.accent_reject), Some(p.accent_reject_soft))
                            .tooltip("Eliminar regla")
                            .show(ui);
                        if delete.clicked() {
                            edits.push(apply(Action::RemoveTransitions {
                                ids: vec![t.id.clone()],
                            }));
                        }
                        let tip = if selected {
                            "Invertir reglas seleccionadas"
                        } else {
                            "Invertir dirección de esta regla"
                        };
                        let invert = Btn::new(p)
                            .icon(icons::ARROW_LEFT_RIGHT)
                            .icon_size(13.0)
                            .height(24.0)
                            .min_width(24.0)
                            .colors(p.text_muted, Color32::TRANSPARENT)
                            .hover(Some(p.accent_selection), Some(p.bg_surface))
                            .enabled(!self_loop)
                            .tooltip(tip)
                            .show(ui);
                        if invert.clicked() {
                            let ids = if selected && st.selected_rules.len() > 1 {
                                std::mem::take(&mut st.selected_rules)
                            } else {
                                vec![t.id.clone()]
                            };
                            if ids.len() >= group.len() {
                                edits.push(Edit::Select(Selection::Edge {
                                    from: to.to_owned(),
                                    to: from.to_owned(),
                                }));
                            }
                            edits.push(apply(Action::InvertTransitions { ids }));
                        }
                    });
                });
            });
        // Ctrl+clic en la fila sin registrar un widget encima: un `interact` sobre
        // el marco quedaría por encima del campo de la regla y le robaría el clic
        // (el campo perdía el foco nada más pulsarlo).
        let ctrl_click = ui.input(|i| i.pointer.primary_clicked() && i.modifiers.command)
            && ui.rect_contains_pointer(row.response.rect);
        if ctrl_click {
            if selected {
                st.selected_rules.retain(|id| id != &t.id);
            } else {
                st.selected_rules.push(t.id.clone());
            }
        }
    }
    let add = Btn::new(p)
        .icon(icons::PLUS)
        .icon_size(12.0)
        .text(s::ACTION_ADD_RULE)
        .border(p.border_strong)
        .dashed()
        .full_width()
        .show(ui);
    if add.clicked() {
        edits.push(apply(Action::AddTransition {
            from: from.to_owned(),
            to: to.to_owned(),
            rule: None,
        }));
    }
    ui.columns(2, |cols| {
        for (col, (title, is_from)) in cols
            .iter_mut()
            .zip([(s::FIELD_ORIGIN, true), (s::FIELD_TARGET, false)])
        {
            col.label(
                RichText::new(title)
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_secondary),
            );
            let current = if is_from { from } else { to };
            let mut chosen = current.to_owned();
            egui::ComboBox::from_id_salt(("edge-end", is_from))
                .selected_text(
                    RichText::new(state_label(project, current)).font(mono_font(design::TEXT_META)),
                )
                .width(col.available_width())
                .show_ui(col, |ui| {
                    for state in &project.states {
                        ui.selectable_value(&mut chosen, state.id.clone(), &state.label);
                    }
                });
            if chosen != current {
                let (next_from, next_to) = if is_from {
                    (chosen.clone(), to.to_owned())
                } else {
                    (from.to_owned(), chosen.clone())
                };
                edits.push(apply(Action::ReassignEdgeGroup {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    next_from: next_from.clone(),
                    next_to: next_to.clone(),
                }));
                edits.push(Edit::Select(Selection::Edge {
                    from: next_from,
                    to: next_to,
                }));
            }
        }
    });
    ui.label(
        RichText::new(s::FIELD_EDGE_NOTE)
            .font(ui_font(design::TEXT_META))
            .color(p.text_secondary),
    );
    let mut note = group
        .iter()
        .find_map(|t| t.comment.clone())
        .unwrap_or_default();
    let response = ui.add(
        egui::TextEdit::multiline(&mut note)
            .id_salt(("edge-note", from, to))
            .font(ui_font(design::TEXT_META))
            .desired_rows(2)
            .desired_width(f32::INFINITY)
            .margin(egui::Margin::symmetric(8, 6))
            .hint_text("Anotación opcional…"),
    );
    if response.changed() {
        edits.push(coalesced(
            format!("edge-note-{from}-{to}"),
            Action::UpdateEdgeGroupComment {
                from: from.to_owned(),
                to: to.to_owned(),
                comment: Some(note),
            },
        ));
    }
    ui.columns(2, |cols| {
        let invert = Btn::new(p)
            .icon(icons::ARROW_LEFT_RIGHT)
            .icon_size(12.0)
            .text(s::ACTION_INVERT)
            .border(p.border_subtle)
            .full_width()
            .enabled(!self_loop)
            .show(&mut cols[0]);
        if invert.clicked() {
            edits.push(apply(Action::InvertEdgeGroup {
                from: from.to_owned(),
                to: to.to_owned(),
            }));
            edits.push(Edit::Select(Selection::Edge {
                from: to.to_owned(),
                to: from.to_owned(),
            }));
        }
        let delete = Btn::new(p)
            .icon(icons::TRASH_2)
            .icon_size(12.0)
            .text("Eliminar arista")
            .colors(p.accent_reject, Color32::TRANSPARENT)
            .hover(Some(p.accent_reject), Some(p.accent_reject_soft))
            .border(alpha(p.accent_reject, 0.4))
            .full_width()
            .show(&mut cols[1]);
        if delete.clicked() {
            edits.push(apply(Action::RemoveTransitions {
                ids: group.iter().map(|t| t.id.clone()).collect(),
            }));
            edits.push(Edit::Select(Selection::None));
        }
    });
}

/// Campo corto centrado. `char_limit: None` deja escribir patrones completos.
fn small_input(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    width: f32,
    hint: &str,
    char_limit: Option<usize>,
) -> Response {
    // Id estable por regla: con un id automático, cualquier aviso que aparezca o
    // desaparezca más arriba al teclear desplaza el id y el campo pierde el foco.
    let mut edit = egui::TextEdit::singleline(value)
        .id_salt(id)
        .font(mono_font(design::TEXT_META))
        .desired_width(width)
        .align(egui::Align2::CENTER_CENTER)
        .margin(egui::Margin::symmetric(4, 5))
        .hint_text(hint);
    if let Some(limit) = char_limit {
        edit = edit.char_limit(limit);
    }
    ui.add(edit)
}

/// `RuleEditor` de la web (sin los botones de invertir/eliminar, que pinta la fila).
fn rule_editor(
    ui: &mut Ui,
    project: &LexoProject,
    t: &lexomata_core::model::Transition,
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    let update = |rule: TransitionRule| {
        coalesced(
            format!("rule-{}", t.id),
            Action::UpdateTransition {
                id: t.id.clone(),
                patch: TransitionPatch {
                    rule: Some(rule),
                    ..Default::default()
                },
            },
        )
    };
    let epsilon_btn = |ui: &mut Ui, text: &str, tip: &str| {
        Btn::new(p)
            .text(text)
            .font(mono_font(design::TEXT_META))
            .colors(p.accent_epsilon, Color32::TRANSPARENT)
            .hover(Some(p.accent_epsilon), Some(p.accent_epsilon_soft))
            .border(alpha(p.accent_epsilon, 0.4))
            .tooltip(tip)
            .show(ui)
    };
    match &t.rule {
        TransitionRule::Fa { .. } => {
            let mut symbol = t.rule.fa_symbol().unwrap_or_default().to_owned();
            if small_input(
                ui,
                ("rule-symbol", &t.id),
                &mut symbol,
                64.0,
                &project.config.epsilon_symbol,
                None,
            )
            .on_hover_text(s::RULE_PATTERN_HINT)
            .changed()
            {
                edits.push(update(TransitionRule::Fa {
                    symbol: (!symbol.is_empty()).then_some(symbol),
                }));
            }
            if epsilon_btn(ui, &project.config.epsilon_symbol, "Convertir en ε").clicked() {
                edits.push(update(TransitionRule::Fa { symbol: None }));
            }
            ui.label(
                RichText::new(rule_symbol_label(project, &t.rule))
                    .font(mono_font(design::TEXT_META))
                    .color(p.text_muted),
            );
        }
        TransitionRule::Tm { operations } => {
            let Some(op) = operations.first() else {
                return;
            };
            let blank = &project.config.blank_symbol;
            let (mut read, mut write, mut mv) = (op.read.clone(), op.write.clone(), op.r#move);
            let mut changed =
                small_input(ui, ("rule-read", &t.id), &mut read, 30.0, blank, Some(1))
                    .on_hover_text("Lee")
                    .changed();
            ui.label(
                RichText::new(";")
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_muted),
            );
            changed |= small_input(ui, ("rule-write", &t.id), &mut write, 30.0, blank, Some(1))
                .on_hover_text("Escribe")
                .changed();
            ui.label(
                RichText::new(",")
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_muted),
            );
            egui::ComboBox::from_id_salt(("move", &t.id))
                .selected_text(RichText::new(mv.to_string()).font(mono_font(design::TEXT_META)))
                .width(36.0)
                .show_ui(ui, |ui| {
                    for m in [TapeMove::L, TapeMove::R, TapeMove::S] {
                        changed |= ui.selectable_value(&mut mv, m, m.to_string()).changed();
                    }
                });
            if epsilon_btn(ui, blank, "Insertar blanco").clicked() {
                read = blank.clone();
                write = blank.clone();
                changed = true;
            }
            if changed {
                let fill = |v: String| if v.is_empty() { blank.clone() } else { v };
                edits.push(update(TransitionRule::Tm {
                    operations: vec![TmOperation {
                        read: fill(read),
                        write: fill(write),
                        r#move: mv,
                    }],
                }));
            }
        }
    }
}

/// Campo con borrador local: se confirma al salir o con Enter (como `CsvField`).
fn draft_field(
    ui: &mut Ui,
    st: &mut InspectorState,
    key: &'static str,
    current: String,
    width: f32,
    hint: &str,
) -> Option<String> {
    let mut text = st
        .drafts
        .get(key)
        .cloned()
        .unwrap_or_else(|| current.clone());
    let response = widgets::text_field(ui, ("draft", key), &mut text, true, width, hint);
    if response.has_focus() {
        st.drafts.insert(key, text);
        None
    } else if response.lost_focus() {
        st.drafts.remove(key);
        (text != current).then_some(text)
    } else {
        st.drafts.remove(key);
        None
    }
}

fn parse_csv(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in text.split(',').map(str::trim).filter(|v| !v.is_empty()) {
        if !out.iter().any(|v| v == value) {
            out.push(value.to_owned());
        }
    }
    out
}

fn project_section(
    ui: &mut Ui,
    st: &mut InspectorState,
    project: &LexoProject,
    report: &ValidationReport,
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    section_title(
        ui,
        p,
        s::SECTION_PROJECT,
        Some(machine_type_label(project.machine_type)),
    );
    let width = ui.available_width();
    let set_config = |config| apply(Action::SetConfig { config });
    field_label(ui, p, s::FIELD_ALPHABET);
    if let Some(text) = draft_field(
        ui,
        st,
        "alphabet",
        project.config.alphabet.join(", "),
        width,
        "0, 1",
    ) {
        let mut config = project.config.clone();
        config.alphabet = parse_csv(&text);
        edits.push(set_config(config));
    }
    if project.machine_type.is_turing() {
        field_label(ui, p, s::FIELD_TAPE_ALPHABET);
        if let Some(text) = draft_field(
            ui,
            st,
            "tape-alphabet",
            project.config.tape_alphabet.join(", "),
            width,
            "0, 1, X, □",
        ) {
            let mut config = project.config.clone();
            config.tape_alphabet = parse_csv(&text);
            edits.push(set_config(config));
        }
        ui.columns(2, |cols| {
            field_label(&mut cols[0], p, s::FIELD_BLANK);
            let w = cols[0].available_width();
            if let Some(text) = draft_field(
                &mut cols[0],
                st,
                "blank",
                project.config.blank_symbol.clone(),
                w,
                "",
            ) {
                let mut config = project.config.clone();
                config.blank_symbol = text
                    .chars()
                    .next()
                    .map(String::from)
                    .unwrap_or_else(|| "□".into());
                edits.push(set_config(config));
            }
            field_label(&mut cols[1], p, s::FIELD_MAX_STEPS);
            let w = cols[1].available_width();
            if let Some(text) = draft_field(
                &mut cols[1],
                st,
                "max-steps",
                project.config.default_max_steps.to_string(),
                w,
                "",
            ) {
                if let Ok(steps) = text.trim().parse() {
                    if steps > 0 {
                        let mut config = project.config.clone();
                        config.default_max_steps = steps;
                        edits.push(set_config(config));
                    }
                }
            }
        });
    } else {
        field_label(ui, p, s::FIELD_EPSILON);
        if let Some(text) = draft_field(
            ui,
            st,
            "epsilon",
            project.config.epsilon_symbol.clone(),
            width,
            "",
        ) {
            let mut config = project.config.clone();
            config.epsilon_symbol = text
                .chars()
                .next()
                .map(String::from)
                .unwrap_or_else(|| "ε".into());
            edits.push(set_config(config));
        }
    }
    ui.add_space(8.0);
    section_title(ui, p, s::SECTION_DIAGNOSTICS, None);
    if report.errors.is_empty() && report.warnings.is_empty() {
        card(p.accent_accept_soft, alpha(p.accent_accept, 0.3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("{}  {}", icons::CHECK, s::DIAGNOSTICS_CLEAN))
                    .font(ui_font(design::TEXT_META))
                    .color(p.accent_accept),
            );
        });
    }
    for error in &report.errors {
        card(p.accent_reject_soft, alpha(p.accent_reject, 0.4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(error.code.to_string())
                    .font(mono_font(design::TEXT_META))
                    .color(p.accent_reject),
            );
            ui.label(
                RichText::new(&error.message)
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_primary),
            );
            if let Some(id) = error.related_ids.as_ref().and_then(|ids| ids.first()) {
                let go = Btn::new(p)
                    .text("Ir al elemento")
                    .font(ui_font(design::TEXT_META))
                    .height(18.0)
                    .pad_x(0.0)
                    .colors(p.accent_selection, Color32::TRANSPARENT)
                    .hover(Some(p.accent_selection), Some(Color32::TRANSPARENT))
                    .show(ui);
                if go.clicked() {
                    if project.state(id).is_some() {
                        edits.push(Edit::Select(Selection::State(id.clone())));
                        edits.push(Edit::FocusState(id.clone()));
                    } else if let Some(t) = project.transitions.iter().find(|t| &t.id == id) {
                        edits.push(Edit::Select(Selection::Edge {
                            from: t.from.clone(),
                            to: t.to.clone(),
                        }));
                    }
                }
            }
        });
    }
    for warning in &report.warnings {
        card(p.accent_warning_soft, alpha(p.accent_warning, 0.4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    icons::ALERT_TRIANGLE,
                    warning_code(warning.code)
                ))
                .font(mono_font(design::TEXT_META))
                .color(p.accent_warning),
            );
            ui.label(
                RichText::new(&warning.message)
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_primary),
            );
        });
    }
}

/// Código tal como lo serializa el motor (`INCOMPLETE_DFA`), igual que en la web.
fn warning_code(code: lexomata_core::validation::WarningCode) -> String {
    serde_json::to_value(code)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

// ---------------------------------------------------------------- Tabla δ

/// Celda de tabla: texto, color y si es "negrita" (estado inicial).
type Cell = (String, Color32, bool);

/// Tabla con cabecera en mayúsculas y una línea bajo cada fila, como las
/// `<table>` del inspector web. `weights` reparte el ancho disponible.
/// Devuelve la fila cuya primera celda se pulsó.
fn table(
    ui: &mut Ui,
    p: &Palette,
    id: &str,
    weights: &[f32],
    header: &[&str],
    rows: &[Vec<Cell>],
    font: f32,
) -> Option<usize> {
    let total: f32 = weights.iter().sum();
    let width = ui.available_width().max(200.0);
    let widths: Vec<f32> = weights.iter().map(|w| w / total * width).collect();
    let mut clicked = None;
    let line = |ui: &mut Ui, color: Color32| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
        ui.painter()
            .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, color));
    };
    ui.push_id(id, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        ui.horizontal(|ui| {
            for (h, w) in header.iter().zip(&widths) {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(*w, 20.0), Sense::hover());
                let job = widgets::spaced(h, bold_font(design::TEXT_META), p.text_muted, 0.0);
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(
                    egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                    galley,
                    p.text_muted,
                );
            }
        });
        line(ui, p.border_subtle);
        for (index, row) in rows.iter().enumerate() {
            ui.horizontal(|ui| {
                for (col, ((text, color, strong), w)) in row.iter().zip(&widths).enumerate() {
                    let sense = if col == 0 {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(*w, 24.0), sense);
                    // El estado inicial va en negrita en la web; aquí, con la UI en negrita.
                    let font = if *strong {
                        bold_font(font)
                    } else {
                        mono_font(font)
                    };
                    let color = if col == 0 && response.hovered() {
                        p.accent_selection
                    } else {
                        *color
                    };
                    let galley = ui.painter().layout_no_wrap(text.clone(), font, color);
                    ui.painter().with_clip_rect(rect).galley(
                        egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                        galley,
                        color,
                    );
                    if response.clicked() {
                        clicked = Some(index);
                    }
                }
            });
            line(ui, alpha(p.border_subtle, 0.6));
        }
    });
    clicked
}

fn delta(ui: &mut Ui, project: &LexoProject, p: &Palette, edits: &mut Vec<Edit>) {
    if project.transitions.is_empty() {
        ui.label(
            RichText::new(
                "Sin transiciones todavía. Usa la herramienta Transición (T) para conectar estados.",
            )
            .font(ui_font(design::TEXT_META))
            .color(p.text_muted),
        );
        return;
    }
    if project.machine_type.is_turing() {
        section_title(
            ui,
            p,
            s::SECTION_DELTA,
            Some(&format!("{} reglas", project.transitions.len())),
        );
        let rows: Vec<Vec<Cell>> = project
            .transitions
            .iter()
            .map(|t| {
                let op = match &t.rule {
                    TransitionRule::Tm { operations } => operations.first(),
                    TransitionRule::Fa { .. } => None,
                };
                let dash = || "—".to_owned();
                vec![
                    (state_label(project, &t.from), p.text_primary, false),
                    (
                        op.map(|o| o.read.clone()).unwrap_or_else(dash),
                        p.text_secondary,
                        false,
                    ),
                    (state_label(project, &t.to), p.text_muted, false),
                    (
                        op.map(|o| o.write.clone()).unwrap_or_else(dash),
                        p.text_secondary,
                        false,
                    ),
                    (
                        op.map(|o| o.r#move.to_string()).unwrap_or_else(dash),
                        p.text_secondary,
                        false,
                    ),
                ]
            })
            .collect();
        let header = ["Desde", "Lee", "→", "Escribe", "Mueve"];
        if let Some(i) = table(
            ui,
            p,
            "delta-tm",
            &[1.0, 0.9, 0.9, 1.2, 1.0],
            &header,
            &rows,
            11.0,
        ) {
            let t = &project.transitions[i];
            edits.push(Edit::Select(Selection::Edge {
                from: t.from.clone(),
                to: t.to.clone(),
            }));
            edits.push(Edit::FocusState(t.from.clone()));
        }
        return;
    }
    let alphabet = ui_alphabet(project);
    section_title(
        ui,
        p,
        s::SECTION_DELTA,
        Some(&format!("{} estados", project.states.len())),
    );
    let targets = |state: &str, symbol: Option<&str>| {
        let list: Vec<String> = project
            .transitions
            .iter()
            .filter(|t| t.from == state && matches!(t.rule, TransitionRule::Fa { .. }))
            .filter(|t| t.rule.fa_symbol() == symbol)
            .map(|t| state_label(project, &t.to))
            .collect();
        if list.is_empty() {
            "—".to_owned()
        } else {
            list.join(", ")
        }
    };
    let mut header: Vec<&str> = vec!["Estado"];
    header.extend(alphabet.iter().map(String::as_str));
    header.push(&project.config.epsilon_symbol);
    let mut weights = vec![1.3];
    weights.extend(std::iter::repeat_n(1.0, alphabet.len() + 1));
    let rows: Vec<Vec<Cell>> = project
        .states
        .iter()
        .map(|state| {
            let mut row: Vec<Cell> = vec![(state.label.clone(), p.text_primary, state.is_initial)];
            row.extend(
                alphabet
                    .iter()
                    .map(|symbol| (targets(&state.id, Some(symbol)), p.text_secondary, false)),
            );
            row.push((targets(&state.id, None), p.accent_epsilon, false));
            row
        })
        .collect();
    if let Some(i) = table(ui, p, "delta-fa", &weights, &header, &rows, 11.0) {
        let id = project.states[i].id.clone();
        edits.push(Edit::Select(Selection::State(id.clone())));
        edits.push(Edit::FocusState(id));
    }
    ui.label(
        RichText::new(s::DELTA_HINT)
            .font(ui_font(design::TEXT_META))
            .color(p.text_muted),
    );
}

// ---------------------------------------------------------------- Formal

fn formal(ui: &mut Ui, st: &mut InspectorState, project: &LexoProject, p: &Palette) {
    let signature = project.updated_at.clone() + &project.id;
    if st.formal.as_ref().is_none_or(|(sig, _)| sig != &signature) {
        st.formal = Some((
            signature,
            get_formal_definition(project).map_err(|e| e.message),
        ));
    }
    let Some((_, result)) = &st.formal else {
        return;
    };
    let definition = match result {
        Ok(definition) => definition,
        Err(message) => {
            card(p.accent_warning_soft, alpha(p.accent_warning, 0.4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(message)
                        .font(ui_font(design::TEXT_META))
                        .color(p.accent_warning),
                );
            });
            return;
        }
    };
    let content = if st.latex {
        definition.latex.clone()
    } else {
        definition.text.clone()
    };
    ui.horizontal(|ui| {
        ui.label(widgets::spaced(
            s::SECTION_DEFINITION,
            bold_font(design::TEXT_META),
            p.text_muted,
            0.0,
        ));
        ui.label(
            RichText::new(&definition.tuple)
                .font(mono_font(design::TEXT_META))
                .color(p.text_muted),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let copied = st
                .copied_at
                .is_some_and(|t| now_ms().saturating_sub(t) < 1400);
            let icon = if copied { icons::CHECK } else { icons::COPY };
            let copy = Btn::new(p)
                .icon(icon)
                .icon_size(13.0)
                .height(24.0)
                .min_width(24.0)
                .tooltip("Copiar definición formal")
                .show(ui);
            if copy.clicked() {
                ui.ctx().copy_text(content.clone());
                st.copied_at = Some(now_ms());
            }
            for (label, latex) in [("LaTeX", true), ("Texto", false)] {
                let active = st.latex == latex;
                let mut btn = Btn::new(p)
                    .text(label)
                    .font(ui_font(design::TEXT_META))
                    .height(22.0);
                if active {
                    btn = btn
                        .colors(p.accent_selection, p.accent_selection_soft)
                        .hover(Some(p.accent_selection), Some(p.accent_selection_soft));
                }
                if btn.show(ui).clicked() {
                    st.latex = latex;
                }
            }
        });
    });
    card(p.bg_surface_elevated, p.border_subtle).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(
            egui::Label::new(
                RichText::new(content)
                    .font(mono_font(design::TEXT_META))
                    .color(p.text_primary),
            )
            .wrap(),
        );
    });
}

// ---------------------------------------------------------------- Lotes

fn batch_signature(project: &LexoProject) -> String {
    format!("{}::{}", project.id, project.updated_at)
}

fn run_batch(project: &LexoProject) -> Result<Vec<BatchRow>, String> {
    let inputs: Vec<String> = project.test_cases.iter().map(|c| c.input.clone()).collect();
    let results: Vec<(&'static str, u32)> = if project.machine_type.is_turing() {
        let cases: Vec<Vec<String>> = inputs.iter().map(|i| vec![i.clone()]).collect();
        tm_batch_run(project, &cases, 0)
            .map_err(|e| e.message)?
            .into_iter()
            .map(|r| {
                let verdict = match r.verdict {
                    TmStatus::Accepted => "ACCEPTED",
                    TmStatus::Rejected => "REJECTED",
                    TmStatus::StepLimit | TmStatus::Running => "STEP_LIMIT",
                };
                (verdict, r.steps)
            })
            .collect()
    } else {
        batch_run(project, &inputs, 0)
            .map_err(|e| e.message)?
            .into_iter()
            .map(|r| {
                let verdict = match r.verdict {
                    FaVerdict::Accepted => "ACCEPTED",
                    FaVerdict::Rejected => "REJECTED",
                    FaVerdict::StepLimit => "STEP_LIMIT",
                };
                (verdict, r.steps)
            })
            .collect()
    };
    Ok(project
        .test_cases
        .iter()
        .zip(results)
        .map(|(case, (actual, steps))| BatchRow {
            input: case.input.clone(),
            expected: case.expected,
            actual,
            steps,
            passed: match actual {
                "STEP_LIMIT" => false,
                "ACCEPTED" => case.expected == ExpectedVerdict::Accept,
                _ => case.expected == ExpectedVerdict::Reject,
            },
        })
        .collect())
}

fn expected_label(expected: ExpectedVerdict) -> &'static str {
    match expected {
        ExpectedVerdict::Accept => s::EXPECTED_ACCEPT,
        ExpectedVerdict::Reject => s::EXPECTED_REJECT,
    }
}

fn batch(
    ui: &mut Ui,
    st: &mut InspectorState,
    project: &LexoProject,
    p: &Palette,
    edits: &mut Vec<Edit>,
) {
    let signature = batch_signature(project);
    if st.batch_signature != signature {
        st.batch_signature = signature;
        st.batch_rows.clear();
        st.batch_error = None;
    }
    section_title(
        ui,
        p,
        s::SECTION_BATCH,
        Some(&format!("{} casos", project.test_cases.len())),
    );
    if project.test_cases.is_empty() {
        ui.label(
            RichText::new(
                "Sin casos todavía. Añade cadenas para validar aceptación y rechazo en lote.",
            )
            .font(ui_font(design::TEXT_META))
            .color(p.text_muted),
        );
    }
    let set_cases = |cases: Vec<TestCase>| apply(Action::SetTestCases { test_cases: cases });
    let mut run_now = false;
    for (index, case) in project.test_cases.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let mut input = case.input.clone();
            let width = (ui.available_width() - 120.0).max(60.0);
            let response = ui.add(
                egui::TextEdit::singleline(&mut input)
                    .id_salt(("batch-case", &case.id))
                    .font(mono_font(design::TEXT_META))
                    .desired_width(width)
                    .margin(egui::Margin::symmetric(6, 6))
                    .hint_text(s::BATCH_PLACEHOLDER),
            );
            if response.changed() {
                let mut cases = project.test_cases.clone();
                cases[index].input = input;
                edits.push(coalesced(
                    format!("tc-input-{}", case.id),
                    Action::SetTestCases { test_cases: cases },
                ));
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                run_now = true;
            }
            let mut expected = case.expected;
            egui::ComboBox::from_id_salt(("expected", &case.id))
                .selected_text(
                    RichText::new(expected_label(expected)).font(ui_font(design::TEXT_META)),
                )
                .width(84.0)
                .show_ui(ui, |ui| {
                    for v in [ExpectedVerdict::Accept, ExpectedVerdict::Reject] {
                        ui.selectable_value(&mut expected, v, expected_label(v));
                    }
                });
            if expected != case.expected {
                let mut cases = project.test_cases.clone();
                cases[index].expected = expected;
                edits.push(set_cases(cases));
            }
            let delete = Btn::new(p)
                .icon(icons::TRASH_2)
                .icon_size(12.0)
                .height(24.0)
                .min_width(24.0)
                .colors(p.text_muted, Color32::TRANSPARENT)
                .hover(Some(p.accent_reject), Some(p.accent_reject_soft))
                .tooltip("Eliminar caso")
                .show(ui);
            if delete.clicked() {
                let mut cases = project.test_cases.clone();
                cases.remove(index);
                edits.push(set_cases(cases));
            }
        });
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let third = ((ui.available_width() - 16.0) / 3.0).max(60.0);
        let add = Btn::new(p)
            .icon(icons::PLUS)
            .icon_size(12.0)
            .text("Caso")
            .border(p.border_strong)
            .dashed()
            .min_width(third)
            .show(ui);
        if add.clicked() {
            let mut cases = project.test_cases.clone();
            cases.push(TestCase {
                id: format!("tc-{}-{}", now_ms(), cases.len()),
                input: String::new(),
                expected: ExpectedVerdict::Accept,
            });
            edits.push(set_cases(cases));
        }
        let paste = Btn::new(p)
            .text("Pegar lista")
            .font(ui_font(design::TEXT_META))
            .border(p.border_subtle)
            .min_width(third)
            .show(ui);
        if paste.clicked() {
            st.bulk_open = !st.bulk_open;
        }
        let run = Btn::new(p)
            .icon(icons::PLAY)
            .icon_size(12.0)
            .text("Ejecutar")
            .font(bold_font(design::TEXT_META))
            .colors(Color32::WHITE, p.accent_selection)
            .hover(Some(Color32::WHITE), Some(alpha(p.accent_selection, 0.9)))
            .min_width(third)
            .enabled(!project.test_cases.is_empty())
            .show(ui);
        if run.clicked() {
            run_now = true;
        }
    });
    if run_now && !project.test_cases.is_empty() {
        match run_batch(project) {
            Ok(rows) => {
                st.batch_rows = rows;
                st.batch_error = None;
            }
            Err(message) => {
                st.batch_rows.clear();
                st.batch_error = Some(message);
            }
        }
    }
    if st.bulk_open {
        card(p.bg_surface_elevated, p.border_subtle).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("1 cadena por línea (opcional: cadena, RECHAZAR).")
                    .font(ui_font(design::TEXT_META))
                    .color(p.text_muted),
            );
            ui.add(
                egui::TextEdit::multiline(&mut st.bulk_text)
                    .id_salt("batch-bulk")
                    .font(mono_font(design::TEXT_META))
                    .desired_rows(4)
                    .desired_width(f32::INFINITY)
                    .hint_text("01\n101, ACEPTAR\n100, RECHAZAR"),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let add = Btn::new(p)
                    .text("Añadir casos")
                    .font(bold_font(design::TEXT_META))
                    .height(24.0)
                    .colors(Color32::WHITE, p.accent_selection)
                    .hover(Some(Color32::WHITE), Some(alpha(p.accent_selection, 0.9)))
                    .show(ui);
                if Btn::new(p)
                    .text("Cancelar")
                    .font(ui_font(design::TEXT_META))
                    .height(24.0)
                    .show(ui)
                    .clicked()
                {
                    st.bulk_open = false;
                }
                if add.clicked() {
                    let stamp = now_ms();
                    let imported: Vec<TestCase> = st
                        .bulk_text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .enumerate()
                        .map(|(i, line)| {
                            let mut parts = line.splitn(2, [',', '\t', ';']);
                            let input = parts.next().unwrap_or_default().trim();
                            let verdict = parts.next().unwrap_or_default().trim().to_uppercase();
                            TestCase {
                                id: format!("tc-bulk-{stamp}-{i}"),
                                input: if input == "ε" {
                                    String::new()
                                } else {
                                    input.to_owned()
                                },
                                expected: if verdict.starts_with("REJ")
                                    || verdict.starts_with("RECH")
                                {
                                    ExpectedVerdict::Reject
                                } else {
                                    ExpectedVerdict::Accept
                                },
                            }
                        })
                        .collect();
                    if !imported.is_empty() {
                        let mut cases = project.test_cases.clone();
                        cases.extend(imported);
                        edits.push(set_cases(cases));
                        st.bulk_text.clear();
                        st.bulk_open = false;
                    }
                }
            });
        });
    }
    if let Some(error) = &st.batch_error {
        card(p.accent_reject_soft, alpha(p.accent_reject, 0.4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(error)
                    .font(ui_font(design::TEXT_META))
                    .color(p.accent_reject),
            );
        });
    }
    if st.batch_rows.is_empty() {
        return;
    }
    let passed = st.batch_rows.iter().filter(|r| r.passed).count();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{passed}/{} pasadas", st.batch_rows.len()))
                .font(mono_font(design::TEXT_META))
                .color(p.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let export = Btn::new(p)
                .text("Exportar CSV")
                .font(ui_font(design::TEXT_META))
                .height(22.0)
                .border(p.border_subtle)
                .show(ui);
            if export.clicked() {
                let mut csv = String::from("Cadena,Esperado,Real,Pasos,Resultado\n");
                for row in &st.batch_rows {
                    let expected = match row.expected {
                        ExpectedVerdict::Accept => "ACCEPT",
                        ExpectedVerdict::Reject => "REJECT",
                    };
                    csv.push_str(&format!(
                        "{:?},{expected},{},{},{}\n",
                        row.input,
                        row.actual,
                        row.steps,
                        if row.passed { "OK" } else { "FALLO" }
                    ));
                }
                let name = format!(
                    "{}-lotes.csv",
                    if project.name.trim().is_empty() {
                        "lexomata"
                    } else {
                        project.name.trim()
                    }
                );
                if let Some(path) = rfd::FileDialog::new().set_file_name(&name).save_file() {
                    let message = match std::fs::write(&path, csv) {
                        Ok(()) => format!("CSV guardado en {}", path.display()),
                        Err(e) => format!("No se pudo guardar el CSV: {e}"),
                    };
                    edits.push(Edit::Notify(message));
                }
            }
        });
    });
    let rows: Vec<Vec<Cell>> = st
        .batch_rows
        .iter()
        .map(|row| {
            let input = if row.input.is_empty() {
                "ε".to_owned()
            } else {
                row.input.clone()
            };
            let (text, color) = match (row.actual, row.passed) {
                ("STEP_LIMIT", _) => ("Límite".to_owned(), p.accent_warning),
                (actual, passed) => {
                    let word = if actual == "ACCEPTED" {
                        "aceptada"
                    } else {
                        "rechazada"
                    };
                    let mark = if passed { "Bien:" } else { "Falla:" };
                    (
                        format!("{mark} {word}"),
                        if passed {
                            p.accent_accept
                        } else {
                            p.accent_reject
                        },
                    )
                }
            };
            vec![
                (input, p.text_primary, false),
                (
                    expected_label(row.expected).to_owned(),
                    p.text_secondary,
                    false,
                ),
                (text, color, false),
                (row.steps.to_string(), p.text_secondary, false),
            ]
        })
        .collect();
    table(
        ui,
        p,
        "batch-results",
        &[1.0, 1.1, 1.4, 0.6],
        &["Cadena", "Esperado", "Real", "Pasos"],
        &rows,
        10.0,
    );
}
