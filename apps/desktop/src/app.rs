//! Ventana principal con la misma disposición que la web (App.tsx):
//! barra superior, lienzo con Dock flotante, inspector a la derecha y barra de
//! simulación abajo. Textos, atajos e iconos vienen de design/ui.toml.

use crate::canvas::{Canvas, Command, Selection, SimHighlight, Tool};
use crate::clock::{new_project_id, now_iso, now_ms};
use crate::files;
use crate::icons;
use crate::inspector::{self, machine_type_label, Edit, InspectorState, Tab};
use crate::simulation::{Simulation, Trace, Verdict};
use crate::theme::{self, alpha, bold_font, mono_font, radius, ui_font, Palette, ThemeId};
use crate::widgets::{self, Btn};
use eframe::egui::{
    self, Color32, Key, KeyboardShortcut, Modifiers, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use lexomata_core::automata::{minimize_dfa, nfa_to_dfa, nfa_to_dfa_with_dead_state};
use lexomata_core::error::EngineErrorCode;
use lexomata_core::examples;
use lexomata_core::model::{LexoProject, MachineType};
use lexomata_core::validation::{validate_machine, ValidationReport};
use lexomata_design::{self as design, ui as dui, ui::strings as s};
use lexomata_editor::labels::{pending_reading_label, rule_symbol_label};
use lexomata_editor::layout::LayoutStrategy;
use lexomata_editor::{ops, Action, Editor};
use std::path::PathBuf;

type ExampleBuilder = fn() -> LexoProject;

const EXAMPLES: [ExampleBuilder; 8] = [
    examples::binary_ending_in_01,
    examples::epsilon_cycle,
    examples::branching_nfa,
    examples::redundant_dfa,
    examples::binary_increment_tm,
    examples::equal_zeros_ones_tm,
    examples::negative_tape_tm,
    examples::infinite_loop_tm,
];

const TOAST_MS: u64 = 3600;

enum Dialog {
    NewProject {
        name: String,
        turing: bool,
        strict: bool,
    },
    Family {
        turing: bool,
    },
    Shortcuts,
    Preferences,
    Export,
    /// Paleta de comandos (Ctrl+K): texto buscado y fila resaltada.
    Palette {
        query: String,
        index: usize,
    },
}

/// Quita acentos y pasa a minúsculas (misma búsqueda que la paleta web).
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'Á' => 'a',
            'é' | 'è' | 'ë' | 'É' => 'e',
            'í' | 'ì' | 'ï' | 'Í' => 'i',
            'ó' | 'ò' | 'ö' | 'Ó' => 'o',
            'ú' | 'ù' | 'ü' | 'Ú' => 'u',
            other => other,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// Comandos de `design/ui.toml` que coinciden con todas las palabras de `query`.
fn palette_matches(
    query: &str,
    turing: bool,
    has_edges: bool,
) -> Vec<&'static lexomata_design::UiItem> {
    let words: Vec<String> = fold(query).split_whitespace().map(str::to_owned).collect();
    dui::COMMANDS
        .iter()
        .filter(|c| !(turing && matches!(c.id, "convert-nfa" | "minimize")))
        .filter(|c| has_edges || c.id != "invert-selection")
        .filter(|c| {
            let hay = fold(&format!("{} {}", c.label, c.id));
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .collect()
}

/// Conflictos de determinismo que detecta la validación del core.
fn conflict_count(report: &ValidationReport) -> usize {
    report
        .errors
        .iter()
        .filter(|e| e.code == EngineErrorCode::NonDeterministicConflict)
        .count()
}

/// Invierte las aristas seleccionadas (Ctrl+K o botón del inspector).
fn invert_selection_action(selection: &Selection) -> Option<Action> {
    let edges = selection.edges();
    (!edges.is_empty()).then_some(Action::InvertEdgeGroups { edges })
}

struct Toast {
    message: String,
    error: bool,
    at: u64,
}

pub struct LexomataApp {
    editor: Editor,
    canvas: Canvas,
    sim: Simulation,
    theme: ThemeId,
    accent: &'static str,
    palette: Palette,
    style_applied: Option<(ThemeId, &'static str)>,
    inspector: InspectorState,
    show_inspector: bool,
    sim_collapsed: bool,
    file_path: Option<PathBuf>,
    toast: Option<Toast>,
    dialog: Option<Dialog>,
    renaming: Option<String>,
    report: (String, ValidationReport),
}

impl LexomataApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let now = now_iso();
        let project = ops::create_project(
            MachineType::Dfa,
            ops::EMPTY_PROJECT_NAME,
            &new_project_id(),
            &now,
        );
        let report = (String::new(), validate_machine(&project));
        let mut app = Self {
            editor: Editor::new(project),
            canvas: Canvas::default(),
            sim: Simulation::default(),
            theme: ThemeId::Dark,
            accent: "cobalt",
            palette: Palette::new(ThemeId::Dark, "cobalt"),
            style_applied: None,
            inspector: InspectorState::default(),
            show_inspector: true,
            sim_collapsed: false,
            file_path: None,
            toast: None,
            dialog: None,
            renaming: None,
            report,
        };
        // Abrir el archivo recibido como argumento (doble clic en un .lexo / .jff).
        if let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) {
            match files::load(&path, &new_project_id(), &now) {
                Ok(project) => {
                    app.notify(format!("Abierto: {}", project.name), false);
                    app.load_project(project, Some(path));
                }
                Err(message) => app.notify(message, true),
            }
        }
        app
    }

    fn notify(&mut self, message: impl Into<String>, error: bool) {
        self.toast = Some(Toast {
            message: message.into(),
            error,
            at: now_ms(),
        });
    }

    fn project(&self) -> &LexoProject {
        self.editor.project()
    }

    fn report(&mut self) -> &ValidationReport {
        let project = self.editor.project();
        let signature = format!("{}::{}", project.id, project.updated_at);
        if self.report.0 != signature {
            self.report = (signature, validate_machine(project));
        }
        &self.report.1
    }

    fn apply(&mut self, action: &Action, select_created: bool) {
        let inverting = matches!(
            action,
            Action::InvertEdgeGroup { .. }
                | Action::InvertTransitions { .. }
                | Action::InvertEdgeGroups { .. }
        );
        let conflicts_before = if inverting {
            conflict_count(self.report())
        } else {
            0
        };
        match self.editor.apply(action, &now_iso()) {
            Ok(outcome) => {
                if select_created {
                    if let Some(id) = outcome.created_ids.first() {
                        self.canvas.selection = Selection::State(id.clone());
                    }
                }
                self.fix_selection();
                // Mismo aviso que `commitInversion` en la web.
                if inverting && !outcome.changed {
                    self.notify(s::INVERT_LOOPS_ONLY, false);
                } else if inverting && conflict_count(self.report()) > conflicts_before {
                    self.notify(s::INVERT_NONDETERMINISTIC, true);
                }
            }
            Err(error) => self.notify(error.message, true),
        }
    }

    fn run(&mut self, command: Command) {
        match command {
            Command::Apply {
                action,
                select_created,
            } => self.apply(&action, select_created),
            Command::BeginTransaction => self.editor.begin_transaction(),
            Command::EndTransaction => self.editor.end_transaction(),
            Command::EditEdge { from, to } => {
                self.canvas.selection = Selection::Edge { from, to };
                self.inspector.tab = Tab::Properties;
                self.show_inspector = true;
            }
        }
    }

    /// Quita la selección si el elemento ya no existe (tras borrar o deshacer).
    fn fix_selection(&mut self) {
        let project = self.editor.project();
        let alive = match &self.canvas.selection {
            Selection::None => true,
            Selection::State(id) => project.state(id).is_some(),
            Selection::Edge { from, to } => project
                .transitions
                .iter()
                .any(|t| &t.from == from && &t.to == to),
            Selection::Edges(edges) => {
                let kept: Vec<_> = edges
                    .iter()
                    .filter(|e| {
                        project
                            .transitions
                            .iter()
                            .any(|t| t.from == e.from && t.to == e.to)
                    })
                    .cloned()
                    .collect();
                if kept.len() != edges.len() {
                    let mut next = Selection::None;
                    for edge in kept {
                        next = next.toggle_edge(edge.from, edge.to);
                    }
                    self.canvas.selection = next;
                }
                true
            }
        };
        if !alive {
            self.canvas.selection = Selection::None;
        }
    }

    fn load_project(&mut self, project: LexoProject, path: Option<PathBuf>) {
        self.editor.reset(project);
        self.file_path = path;
        self.canvas.selection = Selection::None;
        self.canvas.fit_requested = true;
        self.sim.reset();
    }

    fn create(&mut self, machine: MachineType, name: &str) {
        let name = if name.trim().is_empty() {
            ops::EMPTY_PROJECT_NAME
        } else {
            name.trim()
        };
        let project = ops::create_project(machine, name, &new_project_id(), &now_iso());
        self.load_project(project, None);
    }

    fn open(&mut self) {
        let Some(path) = files::open_dialog() else {
            return;
        };
        match files::load(&path, &new_project_id(), &now_iso()) {
            Ok(project) => {
                let jff = path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("jff"));
                let message = if jff {
                    format!("Importado desde JFLAP: {}", project.name)
                } else {
                    format!("Abierto: {}", project.name)
                };
                self.notify(message, false);
                self.load_project(project, Some(path));
            }
            Err(message) => self.notify(message, true),
        }
    }

    fn save(&mut self, save_as: bool) {
        let path = match (&self.file_path, save_as) {
            (Some(path), false) => Some(path.clone()),
            _ => files::save_dialog(self.editor.project()),
        };
        let Some(path) = path else { return };
        match files::save(&path, self.editor.project()) {
            Ok(()) => {
                self.notify("Proyecto guardado como .lexo.", false);
                self.file_path = Some(path);
            }
            Err(message) => self.notify(message, true),
        }
    }

    fn export_jff(&mut self) {
        let Some(path) = files::save_jff_dialog(self.editor.project()) else {
            return;
        };
        match files::save(&path, self.editor.project()) {
            Ok(()) => self.notify("Archivo .jff exportado.", false),
            Err(message) => self.notify(message, true),
        }
    }

    fn convert_nfa(&mut self, with_sink: bool) {
        let result = if with_sink {
            nfa_to_dfa_with_dead_state(self.project(), true)
        } else {
            nfa_to_dfa(self.project())
        };
        match result {
            Ok(result) => {
                let count = result.dfa.states.len();
                self.editor.commit_project(result.dfa, &now_iso());
                self.canvas.selection = Selection::None;
                self.canvas.fit_requested = true;
                self.notify(
                    if with_sink {
                        format!("AFD completo generado con {count} estados.")
                    } else {
                        format!("AFD generado con {count} estados.")
                    },
                    false,
                );
            }
            Err(error) => self.notify(error.message, true),
        }
    }

    fn minimize(&mut self) {
        match minimize_dfa(self.project()) {
            Ok(result) => {
                let message = format!(
                    "AFD minimizado: {} estados, {} inalcanzables eliminados.",
                    result.minimized.states.len(),
                    result.removed_unreachable.len()
                );
                self.editor.commit_project(result.minimized, &now_iso());
                self.canvas.selection = Selection::None;
                self.canvas.fit_requested = true;
                self.notify(message, false);
            }
            Err(error) => self.notify(error.message, true),
        }
    }

    fn layout(&mut self, strategy: LayoutStrategy) {
        let circular = matches!(strategy, LayoutStrategy::Circular);
        self.apply(&Action::AutoLayout { strategy }, false);
        self.canvas.fit_requested = true;
        self.notify(
            if circular {
                "Auto-layout circular aplicado."
            } else {
                "Auto-layout jerárquico aplicado."
            },
            false,
        );
    }

    fn request_family(&mut self, turing: bool) {
        if turing == self.project().machine_type.is_turing() {
            return;
        }
        let project = self.project();
        if project.transitions.is_empty() && project.states.len() <= 1 {
            self.switch_family(turing);
        } else {
            self.dialog = Some(Dialog::Family { turing });
        }
    }

    fn switch_family(&mut self, turing: bool) {
        let name = self.project().name.clone();
        let machine = if turing {
            MachineType::TmSingle
        } else {
            MachineType::Dfa
        };
        self.create(machine, &name);
        self.dialog = None;
        self.notify(
            if turing {
                "Nuevo proyecto de Máquina de Turing listo."
            } else {
                "Nuevo proyecto de Autómata Finito listo."
            },
            false,
        );
    }

    fn delete_selection(&mut self) {
        let action = match &self.canvas.selection {
            Selection::State(id) => Action::RemoveStates {
                ids: vec![id.clone()],
            },
            Selection::Edge { .. } | Selection::Edges(_) => Action::RemoveTransitions {
                ids: self
                    .editor
                    .project()
                    .transitions
                    .iter()
                    .filter(|t| self.canvas.selection.has_edge(&t.from, &t.to))
                    .map(|t| t.id.clone())
                    .collect(),
            },
            Selection::None => return,
        };
        self.apply(&action, false);
    }

    fn focus_state(&mut self, id: &str, view: Vec2) {
        if let Some((x, y)) = self.project().state(id).map(|s| (s.x, s.y)) {
            let zoom = self.canvas.camera.zoom;
            self.canvas.camera.x = x - view.x as f64 / 2.0 / zoom;
            self.canvas.camera.y = y - view.y as f64 / 2.0 / zoom;
        }
    }

    /// Mismos atajos que la guía (design/ui.toml → `SHORTCUT_GROUPS`).
    /// Ejecuta un comando de la paleta (ids de `[[commands]]` en design/ui.toml).
    fn run_command(&mut self, id: &str) {
        match id {
            "new-project" => self.open_new_project_dialog(),
            "open" => self.open(),
            "save" => self.save(false),
            "save-as" => self.save(true),
            "export" => self.dialog = Some(Dialog::Export),
            "undo" => self.apply(&Action::Undo, false),
            "redo" => self.apply(&Action::Redo, false),
            "fit" => self.canvas.fit_requested = true,
            "run" => {
                let project = self.editor.project().clone();
                self.sim.fast_run(&project);
            }
            "layout-layered" => self.layout(LayoutStrategy::Layered),
            "layout-circular" => self.layout(LayoutStrategy::Circular),
            "convert-nfa" => self.convert_nfa(false),
            "minimize" => self.minimize(),
            "invert-selection" => {
                if let Some(action) = invert_selection_action(&self.canvas.selection) {
                    let next = self.canvas.selection.inverted();
                    self.apply(&action, false);
                    self.canvas.selection = next;
                    self.fix_selection();
                }
            }
            "toggle-inspector" => self.show_inspector = !self.show_inspector,
            "tab-properties" | "tab-delta" | "tab-formal" | "tab-batch" => {
                let index = ["tab-properties", "tab-delta", "tab-formal", "tab-batch"]
                    .iter()
                    .position(|t| *t == id)
                    .unwrap_or(0);
                if let Some(tab) = Tab::by_index(index) {
                    self.inspector.tab = tab;
                    self.show_inspector = true;
                }
            }
            "toggle-theme" => self.theme = self.theme.next(),
            "shortcuts" => self.dialog = Some(Dialog::Shortcuts),
            _ => {}
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let ctrl_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        let consume = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));

        if consume(ctrl_shift(Key::S)) {
            self.save(true);
        }
        if consume(ctrl(Key::S)) {
            self.save(false);
        }
        if consume(ctrl(Key::O)) {
            self.open();
        }
        if consume(ctrl(Key::N)) {
            self.open_new_project_dialog();
        }
        if consume(ctrl(Key::E)) {
            self.dialog = Some(Dialog::Export);
        }
        if consume(ctrl(Key::Num0)) {
            self.canvas.fit_requested = true;
        }
        if consume(ctrl(Key::B)) {
            self.show_inspector = !self.show_inspector;
        }
        if consume(ctrl(Key::Enter)) {
            let project = self.editor.project().clone();
            self.sim.fast_run(&project);
        }
        if consume(ctrl(Key::K)) {
            match self.dialog {
                Some(Dialog::Palette { .. }) => self.dialog = None,
                None => {
                    self.dialog = Some(Dialog::Palette {
                        query: String::new(),
                        index: 0,
                    })
                }
                Some(_) => {}
            }
        }
        for (index, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
            .into_iter()
            .enumerate()
        {
            if consume(KeyboardShortcut::new(Modifiers::ALT, key)) {
                if let Some(tab) = Tab::by_index(index) {
                    self.inspector.tab = tab;
                    self.show_inspector = true;
                }
            }
        }
        if ctx.egui_wants_keyboard_input() || self.dialog.is_some() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.dialog = None;
            }
            return;
        }
        if consume(ctrl_shift(Key::Z)) || consume(ctrl(Key::Y)) {
            self.apply(&Action::Redo, false);
        }
        if consume(ctrl(Key::Z)) {
            self.apply(&Action::Undo, false);
        }
        if consume(ctrl(Key::D)) {
            if let Selection::State(id) = &self.canvas.selection {
                if let Some(state) = self.project().state(id).cloned() {
                    self.apply(
                        &Action::PasteSubgraph {
                            states: vec![state],
                            transitions: vec![],
                            offset_x: 40.0,
                            offset_y: 40.0,
                        },
                        true,
                    );
                }
            }
        }
        let pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.is_none());
        let shift_pressed = |key| ctx.input(|i| i.key_pressed(key) && i.modifiers.shift_only());
        for item in dui::TOOLS {
            let key = item
                .shortcut
                .chars()
                .next()
                .and_then(|c| Key::from_name(&c.to_string()));
            if let (Some(key), Some(tool)) = (key, Tool::from_id(item.id)) {
                if pressed(key) {
                    self.canvas.tool = tool;
                }
            }
        }
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Text(t) if t == "?"))
        }) {
            self.dialog = Some(Dialog::Shortcuts);
        }
        if pressed(Key::Escape) {
            self.canvas.cancel();
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_selection();
        }
        if let Selection::State(id) = self.canvas.selection.clone() {
            if pressed(Key::A) {
                self.apply(&Action::ToggleAccepting { id: id.clone() }, false);
            }
            if pressed(Key::I) {
                self.apply(&Action::MarkInitial { id }, false);
            }
        }
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.canvas.zoom_by(1.2);
        }
        if pressed(Key::Minus) {
            self.canvas.zoom_by(1.0 / 1.2);
        }
        if pressed(Key::Num1) {
            self.canvas.camera.zoom = 1.0;
        }
        let project = self.editor.project().clone();
        if pressed(Key::ArrowRight) {
            self.sim.step_forward(&project);
        }
        if pressed(Key::ArrowLeft) {
            self.sim.back();
        }
        if pressed(Key::R) {
            self.sim.input_changed(&project);
        }
        if shift_pressed(Key::Space) {
            self.sim.toggle_play(&project, now_ms());
        }
    }

    fn open_new_project_dialog(&mut self) {
        self.dialog = Some(Dialog::NewProject {
            name: String::new(),
            turing: false,
            strict: true,
        });
    }

    // ------------------------------------------------------------ Barra superior

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Logo
            let (logo, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            ui.painter()
                .rect_filled(logo, radius(design::RADIUS_SM), p.accent_selection);
            ui.painter().text(
                logo.center(),
                egui::Align2::CENTER_CENTER,
                "L",
                bold_font(design::TEXT_META),
                Color32::WHITE,
            );
            ui.label(
                RichText::new(s::APP_NAME)
                    .font(bold_font(design::TEXT_UI))
                    .color(p.text_primary),
            );
            ui.spacing_mut().item_spacing.x = 2.0;
            self.file_menu(ui);
            self.tools_menu(ui);
            widgets::vsep(ui, &p);
            self.project_name(ui);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if widgets::primary_button(ui, &p, Some(icons::DOWNLOAD), s::EXPORT).clicked() {
                    self.dialog = Some(Dialog::Export);
                }
                ui.spacing_mut().item_spacing.x = 2.0;
                if widgets::icon_button(
                    ui,
                    &p,
                    icons::PANEL_RIGHT,
                    s::INSPECTOR,
                    self.show_inspector,
                    true,
                )
                .clicked()
                {
                    self.show_inspector = !self.show_inspector;
                }
                let theme_tip = format!("Tema: {}", self.theme.label());
                if widgets::icon_button(ui, &p, self.theme.icon(), &theme_tip, false, true)
                    .clicked()
                {
                    self.theme = self.theme.next();
                }
                if widgets::icon_button(
                    ui,
                    &p,
                    icons::SLIDERS_HORIZONTAL,
                    s::PREFERENCES,
                    false,
                    true,
                )
                .clicked()
                {
                    self.dialog = Some(Dialog::Preferences);
                }
                if widgets::icon_button(
                    ui,
                    &p,
                    icons::KEYBOARD,
                    "Atajos de teclado (?)",
                    false,
                    true,
                )
                .clicked()
                {
                    self.dialog = Some(Dialog::Shortcuts);
                }
                let can_redo = self.editor.can_redo();
                if widgets::icon_button(ui, &p, icons::REDO_2, s::REDO, false, can_redo).clicked() {
                    self.apply(&Action::Redo, false);
                }
                let can_undo = self.editor.can_undo();
                if widgets::icon_button(ui, &p, icons::UNDO_2, s::UNDO, false, can_undo).clicked() {
                    self.apply(&Action::Undo, false);
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                self.validation_badge(ui);
                let machine = self.project().machine_type;
                if machine.is_finite_automaton() {
                    let strict = machine == MachineType::Dfa;
                    let mut btn = Btn::new(&p)
                        .text(s::STRICT_DFA)
                        .font(bold_font(design::TEXT_META))
                        .height(24.0)
                        .pad_x(6.0)
                        .tooltip(s::STRICT_DFA_TITLE);
                    btn = if strict {
                        btn.colors(p.accent_selection, p.accent_selection_soft)
                            .hover(Some(p.accent_selection), Some(p.accent_selection_soft))
                            .border(alpha(p.accent_selection, 0.5))
                    } else {
                        btn.colors(p.text_muted, p.bg_surface_elevated)
                            .hover(Some(p.text_secondary), Some(p.bg_surface_elevated))
                            .border(p.border_subtle)
                    };
                    if btn.show(ui).clicked() {
                        self.apply(&Action::SetFaStrictMode { strict: !strict }, false);
                    }
                }
                self.family_switch(ui);
            });
        });
    }

    fn menu_trigger(ui: &mut egui::Ui, p: &Palette, icon: Option<&str>, label: &str) -> String {
        let _ = (ui, p);
        match icon {
            Some(icon) => format!("{icon} {label} {}", icons::CHEVRON_DOWN),
            None => format!("{label} {}", icons::CHEVRON_DOWN),
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let label = Self::menu_trigger(ui, &p, None, s::MENU_FILE);
        menu_trigger_button(ui, &p, label, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if widgets::menu_item(
                ui,
                &p,
                icons::FILE_PLUS_2,
                s::FILE_NEW,
                Some("Ctrl N"),
                None,
                true,
            ) {
                self.open_new_project_dialog();
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::FOLDER_OPEN,
                s::FILE_OPEN_LEXO,
                Some("Ctrl O"),
                None,
                true,
            ) {
                self.open();
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::FOLDER_OPEN,
                s::FILE_IMPORT_JFF,
                None,
                None,
                true,
            ) {
                self.open();
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::SAVE,
                s::FILE_SAVE,
                Some("Ctrl S"),
                None,
                true,
            ) {
                self.save(false);
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::SAVE,
                s::FILE_SAVE_AS,
                Some("Ctrl Shift S"),
                None,
                true,
            ) {
                self.save(true);
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::DOWNLOAD,
                s::FILE_EXPORT_JFF,
                None,
                None,
                true,
            ) {
                self.export_jff();
            }
            widgets::menu_separator(ui, &p);
            if widgets::menu_item(
                ui,
                &p,
                icons::IMAGE,
                s::FILE_EXPORT_IMAGE,
                Some("Ctrl E"),
                None,
                true,
            ) {
                self.dialog = Some(Dialog::Export);
            }
            widgets::menu_separator(ui, &p);
            ui.add_space(2.0);
            ui.label(widgets::spaced(
                s::FILE_EXAMPLES,
                bold_font(design::TEXT_META),
                p.text_muted,
                0.0,
            ));
            ui.add_space(2.0);
            for build in EXAMPLES {
                let example = build();
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(248.0, 28.0), Sense::click());
                let hovered = response.hovered();
                if hovered {
                    ui.painter().rect_filled(
                        rect,
                        radius(design::RADIUS_SM),
                        p.bg_surface_elevated,
                    );
                }
                let fg = if hovered {
                    p.text_primary
                } else {
                    p.text_secondary
                };
                ui.painter().text(
                    rect.left_center() + Vec2::new(8.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    &example.name,
                    ui_font(design::TEXT_META),
                    fg,
                );
                ui.painter().text(
                    rect.right_center() - Vec2::new(8.0, 0.0),
                    egui::Align2::RIGHT_CENTER,
                    machine_type_label(example.machine_type),
                    mono_font(design::TEXT_META),
                    p.text_muted,
                );
                if response.clicked() {
                    ui.close();
                    self.notify(format!("Ejemplo cargado: {}", example.name), false);
                    self.load_project(example, None);
                }
            }
        });
    }

    fn tools_menu(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let label = Self::menu_trigger(ui, &p, Some(icons::WAND_2), s::MENU_TOOLS);
        let machine = self.project().machine_type;
        let is_nfa = matches!(machine, MachineType::Nfa | MachineType::NfaEpsilon);
        let is_dfa = machine == MachineType::Dfa;
        menu_trigger_button(ui, &p, label, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let nfa_hint = (!is_nfa).then_some(s::HINT_NEEDS_NFA);
            if widgets::menu_item(
                ui,
                &p,
                icons::NETWORK,
                s::TOOLS_NFA_TO_DFA,
                None,
                nfa_hint,
                is_nfa,
            ) {
                self.convert_nfa(false);
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::NETWORK,
                s::TOOLS_NFA_TO_DFA_SINK,
                None,
                nfa_hint,
                is_nfa,
            ) {
                self.convert_nfa(true);
            }
            let dfa_hint = (!is_dfa).then_some(s::HINT_NEEDS_DFA);
            if widgets::menu_item(
                ui,
                &p,
                icons::MINIMIZE_2,
                s::TOOLS_MINIMIZE,
                None,
                dfa_hint,
                is_dfa,
            ) {
                self.minimize();
            }
            widgets::menu_separator(ui, &p);
            if widgets::menu_item(
                ui,
                &p,
                icons::LAYERS,
                s::TOOLS_LAYOUT_LAYERED,
                None,
                None,
                true,
            ) {
                self.layout(LayoutStrategy::Layered);
            }
            if widgets::menu_item(
                ui,
                &p,
                icons::NETWORK,
                s::TOOLS_LAYOUT_CIRCULAR,
                None,
                None,
                true,
            ) {
                self.layout(LayoutStrategy::Circular);
            }
            widgets::menu_separator(ui, &p);
            if widgets::menu_item(
                ui,
                &p,
                icons::KEYBOARD,
                s::TOOLS_SHORTCUTS,
                Some("?"),
                None,
                true,
            ) {
                self.dialog = Some(Dialog::Shortcuts);
            }
        });
    }

    fn project_name(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        if let Some(draft) = &mut self.renaming {
            let response = ui.add(
                egui::TextEdit::singleline(draft)
                    .id_salt("project-rename")
                    .font(bold_font(design::TEXT_META))
                    .desired_width(180.0)
                    .margin(egui::Margin::symmetric(6, 5)),
            );
            // Foco solo al abrir: pedirlo en cada frame impedía salir con un clic fuera.
            let opened = response.id.with("opened");
            if ui.data(|d| d.get_temp::<bool>(opened).is_none()) {
                response.request_focus();
                ui.data_mut(|d| d.insert_temp(opened, true));
            }
            let cancel = ui.input(|i| i.key_pressed(Key::Escape));
            if cancel || response.lost_focus() {
                ui.data_mut(|d| d.remove::<bool>(opened));
            }
            if cancel {
                self.renaming = None;
            } else if response.lost_focus() {
                let name = draft.trim().to_owned();
                self.renaming = None;
                if !name.is_empty() && name != self.project().name {
                    self.apply(&Action::RenameProject { name }, false);
                }
            }
            return;
        }
        let name = self.project().name.clone();
        let shown = if name.chars().count() > 26 {
            format!("{}…", name.chars().take(25).collect::<String>())
        } else {
            name.clone()
        };
        let clicked = Btn::new(&p)
            .text(&shown)
            .font(bold_font(design::TEXT_META))
            .colors(p.text_primary, Color32::TRANSPARENT)
            .height(24.0)
            .pad_x(6.0)
            .tooltip(s::RENAME_PROJECT)
            .show(ui)
            .clicked();
        if clicked {
            self.renaming = Some(name);
        }
    }

    fn family_switch(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let turing = self.project().machine_type.is_turing();
        // Caja fija de 60×24 con dos segmentos, igual que FAMILY_OPTIONS en TopBar.tsx.
        let (rect, _) = ui.allocate_exact_size(Vec2::new(62.0, 24.0), Sense::hover());
        ui.painter().rect(
            rect,
            radius(design::RADIUS_SM),
            p.bg_surface_elevated,
            Stroke::new(1.0, p.border_subtle),
            StrokeKind::Inside,
        );
        for (i, (label, is_tm)) in [(s::FAMILY_FA, false), (s::FAMILY_TM, true)]
            .into_iter()
            .enumerate()
        {
            let segment = egui::Rect::from_min_size(
                rect.min + Vec2::new(2.0 + i as f32 * 29.0, 2.0),
                Vec2::new(29.0, 20.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(segment));
            let active = turing == is_tm;
            let mut btn = Btn::new(&p)
                .text(label)
                .font(bold_font(design::TEXT_META))
                .height(20.0)
                .min_width(29.0)
                .pad_x(4.0)
                .corner(4.0);
            btn = if active {
                btn.colors(p.text_primary, p.bg_surface)
                    .hover(Some(p.text_primary), Some(p.bg_surface))
            } else {
                btn.colors(p.text_muted, Color32::TRANSPARENT)
                    .hover(Some(p.text_secondary), Some(Color32::TRANSPARENT))
            };
            if btn.show(&mut child).clicked() {
                self.request_family(is_tm);
            }
        }
    }

    fn validation_badge(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let report = self.report();
        let (errors, warnings) = (report.errors.len(), report.warnings.len());
        let (fg, bg, icon, text) = if errors > 0 {
            (
                p.accent_reject,
                p.accent_reject_soft,
                icons::ALERT_TRIANGLE,
                format!("{errors} error{}", if errors > 1 { "es" } else { "" }),
            )
        } else if warnings > 0 {
            (
                p.accent_warning,
                p.accent_warning_soft,
                icons::ALERT_TRIANGLE,
                format!("{warnings} aviso{}", if warnings > 1 { "s" } else { "" }),
            )
        } else {
            (
                p.accent_accept,
                p.accent_accept_soft,
                icons::CHECK_CIRCLE_2,
                s::VALIDATION_OK.to_owned(),
            )
        };
        let tip = if self.show_inspector {
            "Ver diagnóstico"
        } else {
            "Abrir inspector"
        };
        let clicked = Btn::new(&p)
            .icon(icon)
            .icon_size(12.0)
            .text(&text)
            .font(ui_font(design::TEXT_META))
            .pad_x(6.0)
            .colors(fg, bg)
            .hover(Some(fg), Some(bg))
            .border(alpha(fg, 0.4))
            .tooltip(tip)
            .show(ui)
            .clicked();
        if clicked {
            self.show_inspector = true;
            self.inspector.tab = Tab::Properties;
            self.canvas.selection = Selection::None;
        }
    }

    // ------------------------------------------------------------ Simulación

    fn sim_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let project = self.editor.project().clone();
        let turing = project.machine_type.is_turing();
        if self.sim_collapsed {
            ui.horizontal_centered(|ui| {
                ui.label(
                    RichText::new(s::SIM_COLLAPSED)
                        .font(bold_font(design::TEXT_META))
                        .color(p.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let show = Btn::new(&p)
                        .icon(icons::CHEVRON_UP)
                        .icon_size(13.0)
                        .text(s::SIM_SHOW)
                        .height(22.0)
                        .border(p.border_subtle)
                        .hover_border(p.border_strong)
                        .show(ui);
                    if show.clicked() {
                        self.sim_collapsed = false;
                    }
                });
            });
            return;
        }
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        ui.horizontal(|ui| {
            let title = if turing {
                s::SIM_TAPE_TITLE
            } else {
                s::SIM_TITLE
            };
            ui.label(widgets::spaced(
                title,
                bold_font(design::TEXT_META),
                p.text_muted,
                0.0,
            ));
            // Caja de entrada con el botón ε dentro.
            egui::Frame::new()
                .fill(p.bg_surface_elevated)
                .stroke(Stroke::new(1.0, p.border_subtle))
                .corner_radius(radius(design::RADIUS_SM))
                .inner_margin(egui::Margin::symmetric(8, 0))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let placeholder = if turing {
                        s::SIM_TAPE_PLACEHOLDER
                    } else {
                        s::SIM_INPUT_PLACEHOLDER
                    };
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.sim.input)
                            .id_salt("sim-input")
                            .font(mono_font(design::TEXT_META))
                            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 7)))
                            .desired_width(if turing { 190.0 } else { 210.0 })
                            .hint_text(placeholder),
                    );
                    if response.changed() {
                        self.sim.input_changed(&project);
                    }
                    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        self.sim.fast_run(&project);
                    }
                    if !turing {
                        let eps = Btn::new(&p)
                            .text(&project.config.epsilon_symbol)
                            .font(mono_font(design::TEXT_META))
                            .height(20.0)
                            .min_width(18.0)
                            .pad_x(4.0)
                            .colors(p.accent_epsilon, Color32::TRANSPARENT)
                            .hover(Some(p.accent_epsilon), Some(p.accent_epsilon_soft))
                            .tooltip(s::SIM_EPSILON_TITLE)
                            .show(ui);
                        if eps.clicked() {
                            self.sim.input.clear();
                            self.sim.reset();
                        }
                    }
                });
            ui.spacing_mut().item_spacing.x = 4.0;
            let has_trace = self.sim.trace.is_some();
            let reset_tip = if turing {
                s::SIM_TAPE_RESET
            } else {
                s::SIM_RESET
            };
            if widgets::control_button(ui, &p, icons::ROTATE_CCW, reset_tip, true).clicked() {
                self.sim.input_changed(&project);
            }
            if widgets::control_button(
                ui,
                &p,
                icons::CHEVRON_LEFT,
                s::SIM_BACK,
                has_trace && self.sim.step > 0,
            )
            .clicked()
            {
                self.sim.back();
            }
            let (play_icon, play_tip) = if self.sim.playing {
                (icons::PAUSE, s::SIM_PAUSE)
            } else {
                (icons::PLAY, s::SIM_PLAY)
            };
            if widgets::control_button(ui, &p, play_icon, play_tip, true).clicked() {
                self.sim.toggle_play(&project, now_ms());
            }
            let at_end = has_trace && self.sim.step + 1 >= self.sim.len();
            if widgets::control_button(ui, &p, icons::CHEVRON_RIGHT, s::SIM_FORWARD, !at_end)
                .clicked()
            {
                self.sim.step_forward(&project);
            }
            if widgets::control_button(ui, &p, icons::ZAP, s::SIM_FAST, true).clicked() {
                self.sim.fast_run(&project);
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            self.speed_select(ui);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hide = Btn::new(&p)
                    .icon(icons::CHEVRON_DOWN)
                    .icon_size(12.0)
                    .height(22.0)
                    .min_width(22.0)
                    .colors(p.text_muted, Color32::TRANSPARENT)
                    .tooltip(s::SIM_HIDE)
                    .show(ui);
                if hide.clicked() {
                    self.sim_collapsed = true;
                }
                verdict_pill(ui, &p, self.sim.verdict());
                let steps = if turing {
                    format!("{} {}", self.sim.step, s::SIM_STEPS)
                } else {
                    format!(
                        "{}/{} {}",
                        self.sim.step,
                        self.sim.len().saturating_sub(1),
                        s::SIM_STEPS
                    )
                };
                ui.label(
                    RichText::new(steps)
                        .font(mono_font(design::TEXT_META))
                        .color(p.text_muted),
                );
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if turing {
                self.tape(ui, &project);
            } else {
                self.fa_details(ui, &project);
            }
            if let Some(error) = &self.sim.error {
                ui.label(
                    RichText::new(error)
                        .font(ui_font(design::TEXT_META))
                        .color(p.accent_reject),
                );
            }
        });
    }

    /// Un solo control de velocidad (igual que el `<select>` de la web).
    fn speed_select(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        let current = self.sim.speed_ms;
        let label_of = |ms: u64| {
            dui::SIM_SPEEDS
                .iter()
                .find(|(_, v)| *v == ms)
                .map_or_else(|| format!("{ms} ms"), |(l, v)| format!("{l} ({v} ms)"))
        };
        ui.label(
            RichText::new("Velocidad")
                .font(ui_font(design::TEXT_META))
                .color(p.text_secondary),
        );
        egui::ComboBox::from_id_salt("sim-speed")
            .selected_text(
                RichText::new(label_of(current))
                    .font(ui_font(design::TEXT_UI))
                    .color(p.text_primary),
            )
            .show_ui(ui, |ui| {
                for (_, ms) in dui::SIM_SPEEDS {
                    if ui
                        .selectable_label(
                            current == *ms,
                            RichText::new(label_of(*ms)).font(ui_font(design::TEXT_UI)),
                        )
                        .clicked()
                    {
                        self.sim.set_speed(*ms);
                    }
                }
            });
    }

    fn fa_details(&self, ui: &mut egui::Ui, project: &LexoProject) {
        let p = self.palette;
        let snapshot = match &self.sim.trace {
            Some(Trace::Fa(trace)) => trace.steps.get(self.sim.step),
            _ => None,
        };
        let has_trace = snapshot.is_some();
        let consumed = snapshot.map_or(0, |s| s.input_index);
        let chars: Vec<char> = self.sim.input.chars().collect();
        if chars.is_empty() {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(96.0, 26.0), Sense::hover());
            widgets::dashed_rect(ui.painter(), rect, p.border_strong);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                s::SIM_EMPTY,
                mono_font(design::TEXT_META),
                p.accent_epsilon,
            );
        }
        // Al terminar, toda la cinta toma el color del resultado (igual que la web).
        let final_tone = match self.sim.verdict() {
            Some(Verdict::Accepted) => {
                Some((p.accent_accept_soft, p.accent_accept, p.accent_accept))
            }
            Some(Verdict::Rejected) => {
                Some((p.accent_reject_soft, p.accent_reject, p.accent_reject))
            }
            _ => None,
        };
        for (index, c) in chars.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            let (fill, border, fg) = if let Some(tone) = final_tone {
                tone
            } else if has_trace && index == consumed {
                (p.accent_active_soft, p.accent_active, p.accent_active)
            } else if index < consumed {
                (p.bg_surface_elevated, Color32::TRANSPARENT, p.text_muted)
            } else {
                (p.bg_surface_elevated, p.border_subtle, p.text_primary)
            };
            ui.painter().rect(
                rect,
                radius(design::RADIUS_SM),
                fill,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                c.to_string(),
                mono_font(design::TEXT_UI),
                fg,
            );
        }
        ui.add_space(4.0);
        let active_ids: Vec<String> = match snapshot {
            Some(s) => s.active_state_ids.clone(),
            None => project
                .states
                .iter()
                .filter(|s| s.is_initial)
                .map(|s| s.id.clone())
                .collect(),
        };
        if let Some(s) = snapshot {
            let names: Vec<String> = s
                .active_state_ids
                .iter()
                .map(|id| project.state(id).map_or(id.clone(), |st| st.label.clone()))
                .collect();
            let mut job = egui::text::LayoutJob::default();
            let fmt = |color| egui::TextFormat::simple(mono_font(design::TEXT_META), color);
            job.append(&format!("{} ", s::SIM_ACTIVE), 0.0, fmt(p.text_secondary));
            job.append(&names.join(", "), 0.0, fmt(p.accent_active));
            if s.active_state_ids.len() > 1 {
                job.append(
                    &format!(" · {} ramas", s.active_state_ids.len()),
                    0.0,
                    fmt(p.text_secondary),
                );
            }
            if s.branches_truncated {
                job.append(" · traza truncada", 0.0, fmt(p.text_secondary));
            }
            ui.label(job);
            if let Some(reading) = pending_reading_label(project, &s.pending_transitions) {
                let mut job = egui::text::LayoutJob::default();
                job.append(&format!("{} ", s::SIM_READING), 0.0, fmt(p.text_secondary));
                job.append(&reading, 0.0, fmt(p.accent_active));
                ui.label(job);
            }
        }
        let outgoing: Vec<String> = project
            .transitions
            .iter()
            .filter(|t| active_ids.contains(&t.from))
            .map(|t| {
                format!(
                    "{}→{}",
                    rule_symbol_label(project, &t.rule),
                    project
                        .state(&t.to)
                        .map_or(t.to.clone(), |s| s.label.clone())
                )
            })
            .collect();
        if !outgoing.is_empty() {
            let mut text = format!(
                "Salientes: {}",
                outgoing
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if outgoing.len() > 4 {
                text.push_str(&format!(" +{}", outgoing.len() - 4));
            }
            chip(ui, &p, &text, p.text_muted);
        }
    }

    fn tape(&self, ui: &mut egui::Ui, project: &LexoProject) {
        let p = self.palette;
        let blank = &project.config.blank_symbol;
        let (snapshot, fired) = match &self.sim.trace {
            Some(Trace::Tm { snapshots, fired }) => (
                snapshots.get(self.sim.step),
                fired.get(self.sim.step).cloned().flatten(),
            ),
            _ => (None, None),
        };
        let head = snapshot.map_or(0, |s| s.tape.head_index);
        let input: Vec<char> = self.sim.input.chars().collect();
        let min = (head - 9)
            .min(snapshot.map_or(0, |s| s.tape.min_index - 2))
            .min(-1);
        let max = (head + 9)
            .max(snapshot.map_or(0, |s| s.tape.max_index + 2))
            .max(input.len() as i64 + 1);
        let tape_width = (ui.available_width() - 300.0).max(200.0);
        egui::ScrollArea::horizontal()
            .id_salt("tape")
            .max_width(tape_width)
            // Mantiene el cabezal centrado, como `scrollIntoView` en la web.
            .horizontal_scroll_offset(
                ((head - min) as f32 * 40.0 + 30.0 - tape_width / 2.0).max(0.0),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        RichText::new("…")
                            .font(mono_font(design::TEXT_META))
                            .color(p.text_muted),
                    );
                    for index in min..=max {
                        let symbol = match snapshot {
                            Some(s) => s.tape.cells.get(&index).cloned(),
                            None => usize::try_from(index)
                                .ok()
                                .and_then(|i| input.get(i))
                                .map(|c| c.to_string()),
                        }
                        .unwrap_or_else(|| blank.clone());
                        let is_head = index == head;
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(36.0, 48.0), Sense::hover());
                        let cell = egui::Rect::from_min_size(rect.min, Vec2::splat(36.0));
                        let (fill, border, width, fg) = if is_head {
                            (p.accent_active_soft, p.accent_active, 2.0, p.accent_active)
                        } else {
                            (p.bg_surface_elevated, p.border_subtle, 1.0, p.text_primary)
                        };
                        ui.painter().rect(
                            cell,
                            radius(design::RADIUS_SM),
                            fill,
                            Stroke::new(width, border),
                            StrokeKind::Inside,
                        );
                        let fg = if &symbol == blank && !is_head {
                            p.accent_epsilon
                        } else {
                            fg
                        };
                        ui.painter().text(
                            cell.center(),
                            egui::Align2::CENTER_CENTER,
                            &symbol,
                            mono_font(design::TEXT_UI),
                            fg,
                        );
                        ui.painter().text(
                            egui::pos2(cell.center().x, rect.bottom() - 5.0),
                            egui::Align2::CENTER_CENTER,
                            index.to_string(),
                            mono_font(design::TEXT_META),
                            p.text_muted,
                        );
                    }
                    ui.label(
                        RichText::new("…")
                            .font(mono_font(design::TEXT_META))
                            .color(p.text_muted),
                    );
                });
            });
        let state = snapshot
            .map(|s| {
                project
                    .state(&s.current_state_id)
                    .map_or(s.current_state_id.clone(), |st| st.label.clone())
            })
            .unwrap_or_else(|| "—".into());
        chip(ui, &p, &format!("Estado: {state}"), p.text_secondary);
        chip(ui, &p, &format!("Cabezal: {head}"), p.text_secondary);
        if let Some(rule) = fired
            .as_deref()
            .and_then(|id| project.transitions.iter().find(|t| t.id == id))
        {
            chip(
                ui,
                &p,
                &format!("Última: {}", rule_symbol_label(project, &rule.rule)),
                p.text_secondary,
            );
        }
    }

    // ------------------------------------------------------------ Diálogos y avisos

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let p = self.palette;
        let mut keep = true;
        let modal = egui::Modal::new(egui::Id::unique("dialog"))
            .backdrop_color(Color32::from_black_alpha(110))
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .corner_radius(radius(design::RADIUS_LG))
                    .shadow(p.shadow_panel)
                    .inner_margin(egui::Margin::same(20)),
            );
        let turing = self.project().machine_type.is_turing();
        let has_edges = !self.canvas.selection.edges().is_empty();
        let mut palette_run: Option<&'static str> = None;
        let response = modal.show(ctx, |ui| match &mut dialog {
            Dialog::NewProject {
                name,
                turing,
                strict,
            } => {
                ui.set_width(460.0);
                modal_header(ui, &p, s::FILE_NEW, "Elige el tipo de máquina. En AF puedes activar o desactivar AFD estricto en cualquier momento.");
                widgets::field_label(ui, &p, "Nombre");
                widgets::text_field(ui, "new-project-name", name, false, ui.available_width(), ops::EMPTY_PROJECT_NAME);
                ui.columns(2, |cols| {
                    for (col, (is_tm, title, desc, icon)) in cols.iter_mut().zip([
                        (false, "Autómata Finito (AF)", "Reconoce lenguajes regulares. Puedes activar modo estricto AFD o permitir ε y múltiples caminos (AFN).", icons::CIRCLE_DOT),
                        (true, "Máquina de Turing (MT)", "Cinta infinita con lectura, escritura y movimiento del cabezal (L, R, S).", icons::CPU),
                    ]) {
                        let active = *turing == is_tm;
                        let frame = egui::Frame::new()
                            .fill(if active { p.accent_selection_soft } else { p.bg_surface_elevated })
                            .stroke(Stroke::new(1.0, if active { p.accent_selection } else { p.border_subtle }))
                            .corner_radius(radius(design::RADIUS_MD))
                            .inner_margin(egui::Margin::same(12))
                            .show(col, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(icon).font(ui_font(design::TEXT_TITLE)).color(if active { p.accent_selection } else { p.text_secondary }));
                                ui.label(RichText::new(title).font(bold_font(design::TEXT_META)).color(p.text_primary));
                                ui.label(RichText::new(desc).font(ui_font(design::TEXT_META)).color(p.text_secondary));
                            });
                        if frame.response.interact(Sense::click()).clicked() {
                            *turing = is_tm;
                        }
                    }
                });
                if !*turing {
                    ui.checkbox(strict, "Modo estricto AFD (1 transición por símbolo, sin ε)");
                }
                widgets::card(p.bg_surface_elevated, p.border_subtle).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Se creará un estado inicial q0. Doble clic en el lienzo añade estados; arrastra desde el borde de un estado para crear transiciones.").font(ui_font(design::TEXT_META)).color(p.text_secondary));
                });
                let (cancel, ok) = modal_footer(ui, &p, "Crear proyecto");
                if cancel {
                    keep = false;
                }
                if ok {
                    let machine = match (*turing, *strict) {
                        (true, _) => MachineType::TmSingle,
                        (false, true) => MachineType::Dfa,
                        (false, false) => MachineType::Nfa,
                    };
                    let name = name.clone();
                    self.create(machine, &name);
                    self.notify("Proyecto creado.", false);
                    keep = false;
                }
            }
            Dialog::Family { turing } => {
                ui.set_width(420.0);
                let title = if *turing {
                    "Cambiar a Máquina de Turing (MT)"
                } else {
                    "Cambiar a Autómata Finito (AF)"
                };
                modal_header(ui, &p, title, "Autómata Finito y Máquina de Turing son modelos distintos y no comparten reglas.");
                ui.label(RichText::new(format!(
                    "Se abrirá un proyecto limpio de {} con estado inicial q0. Guarda antes tu proyecto actual si quieres conservarlo.",
                    if *turing { "Máquina de Turing" } else { "Autómata Finito" }
                )).font(ui_font(design::TEXT_META)).color(p.text_secondary));
                let (cancel, ok) = modal_footer(ui, &p, "Crear proyecto nuevo");
                if cancel {
                    keep = false;
                }
                if ok {
                    let turing = *turing;
                    self.switch_family(turing);
                    keep = false;
                }
            }
            Dialog::Shortcuts => {
                ui.set_width(760.0);
                modal_header(ui, &p, s::TOOLS_SHORTCUTS, "Los mismos atajos en la web y en el escritorio.");
                ui.columns(2, |cols| {
                    for (i, group) in dui::SHORTCUT_GROUPS.iter().enumerate() {
                        let col = &mut cols[i % 2];
                        col.label(widgets::spaced(
group.title, bold_font(design::TEXT_META), p.text_muted, 0.0,));
                        for (keys, label) in group.items {
                            shortcut_row(col, &p, keys, label);
                        }
                        col.add_space(8.0);
                    }
                });
                right_row(ui, |ui| {
                    if widgets::primary_button(ui, &p, None, "Entendido").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Preferences => {
                ui.set_width(420.0);
                modal_header(ui, &p, s::PREFERENCES, "Ajusta el espacio de trabajo a tu gusto.");
                ui.label(RichText::new("Tema").font(bold_font(design::TEXT_META)).color(p.text_secondary));
                ui.horizontal(|ui| {
                    for theme in ThemeId::ALL {
                        let active = self.theme == theme;
                        let mut btn = Btn::new(&p).text(theme.label()).border(p.border_subtle);
                        if active {
                            btn = btn.colors(p.accent_selection, p.accent_selection_soft).border(p.accent_selection);
                        }
                        if btn.show(ui).clicked() {
                            self.theme = theme;
                        }
                    }
                });
                ui.label(RichText::new("Color de acento").font(bold_font(design::TEXT_META)).color(p.text_secondary));
                ui.horizontal(|ui| {
                    for (id, label) in theme::ACCENTS {
                        let active = self.accent == id;
                        let swatch = Palette::new(self.theme, id).accent_selection;
                        let mut btn = Btn::new(&p).icon("●").icon_size(11.0).text(label).border(p.border_subtle);
                        btn = if active {
                            btn.colors(p.text_primary, p.accent_selection_soft).border(p.accent_selection)
                        } else {
                            btn
                        };
                        let response = btn.show(ui);
                        ui.painter().circle_filled(
                            egui::pos2(response.rect.left() + 13.0, response.rect.center().y),
                            5.0,
                            swatch,
                        );
                        if response.clicked() {
                            self.accent = id;
                        }
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.canvas.show_grid, "Mostrar grilla");
                ui.checkbox(&mut self.canvas.snap, "Ajustar a rejilla");
                ui.checkbox(&mut self.canvas.show_notes, "Mostrar notas inline");
                right_row(ui, |ui| {
                    if widgets::primary_button(ui, &p, None, "Listo").clicked() {
                        keep = false;
                    }
                });
            }
            Dialog::Palette { query, index } => {
                ui.set_width(300.0);
                let input = ui.add(
                    egui::TextEdit::singleline(query)
                        .hint_text("Escribe una acción…")
                        .font(ui_font(design::TEXT_BODY))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(8, 8)),
                );
                input.request_focus();
                if input.changed() {
                    *index = 0;
                }
                let items = palette_matches(query, turing, has_edges);
                let (down, up, enter) = ui.input(|i| {
                    (
                        i.key_pressed(Key::ArrowDown),
                        i.key_pressed(Key::ArrowUp),
                        i.key_pressed(Key::Enter),
                    )
                });
                if down {
                    *index = (*index + 1).min(items.len().saturating_sub(1));
                }
                if up {
                    *index = index.saturating_sub(1);
                }
                if enter {
                    if let Some(item) = items.get(*index) {
                        palette_run = Some(item.id);
                    }
                    keep = false;
                }
                ui.add_space(6.0);
                if items.is_empty() {
                    ui.label(
                        RichText::new(format!("Ninguna acción coincide con «{query}»."))
                            .font(ui_font(design::TEXT_UI))
                            .color(p.text_secondary),
                    );
                }
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (i, item) in items.iter().enumerate() {
                        let fill = if i == *index {
                            p.accent_selection_soft
                        } else {
                            Color32::TRANSPARENT
                        };
                        let icon = if item.icon.is_empty() {
                            " "
                        } else {
                            icons::by_name(item.icon)
                        };
                        let shortcut = (!item.shortcut.is_empty()).then_some(item.shortcut);
                        let clicked = egui::Frame::new()
                            .fill(fill)
                            .corner_radius(radius(design::RADIUS_SM))
                            .show(ui, |ui| {
                                widgets::menu_item(ui, &p, icon, item.label, shortcut, None, true)
                            })
                            .inner;
                        if clicked {
                            palette_run = Some(item.id);
                            keep = false;
                        }
                    }
                });
            }
            Dialog::Export => {
                ui.set_width(420.0);
                modal_header(ui, &p, s::EXPORT, "Guarda el proyecto o expórtalo a otros formatos.");
                if widgets::menu_item(ui, &p, icons::SAVE, s::FILE_SAVE, Some("Ctrl S"), None, true) {
                    self.save(false);
                    keep = false;
                }
                if widgets::menu_item(ui, &p, icons::DOWNLOAD, s::FILE_EXPORT_JFF, None, None, true) {
                    self.export_jff();
                    keep = false;
                }
                widgets::menu_item(ui, &p, icons::IMAGE, s::FILE_EXPORT_IMAGE, None, Some("Próximamente en escritorio"), false);
                ui.add_space(6.0);
                right_row(ui, |ui| {
                    if widgets::outline_button(ui, &p, None, "Cerrar").clicked() {
                        keep = false;
                    }
                });
            }
        });
        if response.should_close() {
            keep = false;
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
        if let Some(id) = palette_run {
            self.run_command(id);
        }
    }

    fn toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        let elapsed = now_ms().saturating_sub(toast.at);
        if elapsed > TOAST_MS {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(TOAST_MS - elapsed));
        let p = self.palette;
        let (fg, bg, border, icon) = if toast.error {
            (
                p.accent_reject,
                p.accent_reject_soft,
                alpha(p.accent_reject, 0.4),
                icons::ALERT_TRIANGLE,
            )
        } else {
            (
                p.accent_accept,
                p.bg_surface,
                p.border_subtle,
                icons::CHECK_CIRCLE_2,
            )
        };
        let message = toast.message.clone();
        let mut close = false;
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 56.0))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(if toast.error { bg } else { p.bg_surface })
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(radius(design::RADIUS_MD))
                    .shadow(p.shadow_float)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(360.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(icon)
                                    .font(ui_font(design::TEXT_BODY))
                                    .color(fg),
                            );
                            ui.label(
                                RichText::new(message)
                                    .font(ui_font(design::TEXT_META))
                                    .color(p.text_primary),
                            );
                            if Btn::new(&p)
                                .icon(icons::X)
                                .icon_size(11.0)
                                .height(18.0)
                                .min_width(18.0)
                                .show(ui)
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
            });
        if close {
            self.toast = None;
        }
    }
}

/// Disparador de menú sin marco (como "Archivo ⌄" en la web).
fn menu_trigger_button(
    ui: &mut egui::Ui,
    p: &Palette,
    label: String,
    content: impl FnOnce(&mut egui::Ui),
) {
    let button = egui::Button::new(
        RichText::new(label)
            .font(ui_font(design::TEXT_META))
            .color(p.text_secondary),
    )
    .frame_when_inactive(false)
    .min_size(Vec2::new(0.0, 28.0));
    egui::containers::menu::MenuButton::from_button(button).ui(ui, content);
}

/// Fila alineada a la derecha con altura fija (no ocupa todo el alto disponible).
fn right_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 30.0),
        egui::Layout::right_to_left(egui::Align::Center),
        add,
    );
}

/// Fila de la guía de atajos: descripción a la izquierda y teclas a la derecha.
fn shortcut_row(ui: &mut egui::Ui, p: &Palette, keys: &str, label: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let painter = ui.painter();
    let keys_galley = painter.layout_no_wrap(
        keys.to_owned(),
        mono_font(design::TEXT_META),
        p.text_primary,
    );
    let key_rect = egui::Rect::from_min_size(
        egui::pos2(
            rect.right() - keys_galley.size().x - 12.0,
            rect.center().y - 9.0,
        ),
        Vec2::new(keys_galley.size().x + 12.0, 18.0),
    );
    painter.rect(
        key_rect,
        radius(4.0),
        p.bg_surface_elevated,
        Stroke::new(1.0, p.border_subtle),
        StrokeKind::Inside,
    );
    painter.galley(
        key_rect.center() - keys_galley.size() / 2.0,
        keys_galley,
        p.text_primary,
    );
    let label_rect =
        egui::Rect::from_min_max(rect.min, egui::pos2(key_rect.left() - 8.0, rect.max.y));
    let galley = painter.layout(
        label.to_owned(),
        ui_font(design::TEXT_META),
        p.text_secondary,
        label_rect.width(),
    );
    painter.with_clip_rect(label_rect).galley(
        egui::pos2(
            label_rect.left(),
            label_rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        p.text_secondary,
    );
}

fn modal_header(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: &str) {
    ui.label(
        RichText::new(title)
            .font(bold_font(design::TEXT_TITLE))
            .color(p.text_primary),
    );
    ui.label(
        RichText::new(subtitle)
            .font(ui_font(design::TEXT_META))
            .color(p.text_secondary),
    );
    ui.add_space(6.0);
}

/// Pie de diálogo: Cancelar + acción principal. Devuelve (cancelar, aceptar).
fn modal_footer(ui: &mut egui::Ui, p: &Palette, primary: &str) -> (bool, bool) {
    ui.add_space(6.0);
    let mut out = (false, false);
    right_row(ui, |ui| {
        out.1 = widgets::primary_button(ui, p, None, primary).clicked();
        out.0 = widgets::outline_button(ui, p, None, "Cancelar").clicked();
    });
    out
}

fn chip(ui: &mut egui::Ui, p: &Palette, text: &str, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), mono_font(design::TEXT_META), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + Vec2::new(12.0, 6.0), Sense::hover());
    ui.painter().rect_stroke(
        rect,
        radius(design::RADIUS_SM),
        Stroke::new(1.0, p.border_subtle),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn verdict_pill(ui: &mut egui::Ui, p: &Palette, verdict: Option<Verdict>) {
    let (text, fg, bg, border) = match verdict {
        None => (
            s::SIM_IDLE,
            p.text_muted,
            Color32::TRANSPARENT,
            p.border_subtle,
        ),
        Some(Verdict::Accepted) => (
            s::SIM_ACCEPTED,
            p.accent_accept,
            p.accent_accept_soft,
            alpha(p.accent_accept, 0.4),
        ),
        Some(Verdict::Rejected) => (
            s::SIM_REJECTED,
            p.accent_reject,
            p.accent_reject_soft,
            alpha(p.accent_reject, 0.4),
        ),
        Some(Verdict::StepLimit) => (
            s::SIM_STEP_LIMIT,
            p.accent_warning,
            p.accent_warning_soft,
            alpha(p.accent_warning, 0.4),
        ),
        Some(Verdict::Running) => (
            s::SIM_RUNNING,
            p.accent_active,
            p.accent_active_soft,
            alpha(p.accent_active, 0.4),
        ),
    };
    widgets::pill(ui, text, fg, bg, border);
}

impl eframe::App for LexomataApp {
    /// Fondo bajo los paneles: el de la superficie, para que los bordes
    /// semitransparentes se vean igual que en la web (también en temas claros).
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.palette.bg_surface.to_normalized_gamma_f32()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        if self.style_applied != Some((self.theme, self.accent)) {
            self.palette = Palette::new(self.theme, self.accent);
            theme::apply(ctx, &self.palette);
            self.style_applied = Some((self.theme, self.accent));
        }
        let p = self.palette;
        self.shortcuts(ctx);
        self.sim.invalidate_if_stale(self.editor.project());
        if self.sim.tick(now_ms()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }

        egui::Panel::top("top")
            .exact_size(design::TOPBAR_HEIGHT)
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .inner_margin(egui::Margin::symmetric(12, 0)),
            )
            .show(ui, |ui| self.top_bar(ui));

        if self.show_inspector {
            let project = self.editor.project().clone();
            let selection = self.canvas.selection.clone();
            let report = self.report().clone();
            let panel = egui::Panel::right("inspector")
                .default_size(self.inspector.width)
                .size_range(design::INSPECTOR_MIN_WIDTH..=design::INSPECTOR_MAX_WIDTH)
                .resizable(true)
                .frame(
                    egui::Frame::new()
                        .fill(p.bg_surface)
                        .stroke(Stroke::new(1.0, p.border_subtle)),
                )
                .show(ui, |ui| {
                    inspector::show(ui, &mut self.inspector, &project, &selection, &report, &p)
                });
            self.inspector.width = panel.response.rect.width();
            let view = ctx.content_rect().size();
            for edit in panel.inner {
                match edit {
                    Edit::Command(command) => self.run(command),
                    Edit::Coalesced { key, action } => {
                        if let Err(error) =
                            self.editor
                                .apply_coalesced(&key, &action, &now_iso(), now_ms())
                        {
                            self.notify(error.message, true);
                        }
                        self.fix_selection();
                    }
                    Edit::Select(selection) => self.canvas.selection = selection,
                    Edit::FocusState(id) => self.focus_state(&id, view * 0.6),
                    Edit::Close => self.show_inspector = false,
                    Edit::Notify(message) => self.notify(message, false),
                }
            }
        }

        egui::Panel::bottom("sim")
            .frame(
                egui::Frame::new()
                    .fill(p.bg_surface)
                    .stroke(Stroke::new(1.0, p.border_subtle))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| self.sim_bar(ui));

        let active = self.sim.active_states();
        let fired = self.sim.fired_transitions();
        let project = self.editor.project().clone();
        // Avisos de validación ligados a estados (igual que `stateIssues` en la web).
        let mut issues: std::collections::HashMap<String, (String, bool)> =
            std::collections::HashMap::new();
        {
            let state_ids: std::collections::HashSet<String> =
                project.states.iter().map(|st| st.id.clone()).collect();
            let report = self.report().clone();
            for e in &report.errors {
                for id in e.related_ids.iter().flatten() {
                    if state_ids.contains(id) {
                        issues.insert(id.clone(), (e.message.clone(), true));
                    }
                }
            }
            for w in &report.warnings {
                for id in &w.related_ids {
                    if state_ids.contains(id) {
                        issues
                            .entry(id.clone())
                            .or_insert((w.message.clone(), false));
                    }
                }
            }
        }
        let commands = egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| {
                self.canvas.show(
                    ui,
                    &project,
                    &p,
                    &SimHighlight {
                        active_states: &active,
                        fired_transitions: &fired,
                        issues: &issues,
                    },
                )
            })
            .inner;
        for command in commands {
            self.run(command);
        }
        self.dialogs(ctx);
        self.toast(ctx);
    }
}
