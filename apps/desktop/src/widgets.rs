//! Controles con el mismo aspecto que los componentes de la web
//! (IconButton, ControlButton, MenuItem, SectionTitle, pills…).

use crate::theme::{alpha, bold_font, mono_font, radius, ui_font, Palette};
use eframe::egui::{
    self, text::LayoutJob, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, TextFormat, Ui, Vec2,
};
use lexomata_design as design;

/// Botón dibujado a mano para controlar colores, bordes y tamaños como en CSS.
#[derive(Clone)]
pub struct Btn<'a> {
    icon: Option<&'a str>,
    text: Option<&'a str>,
    font: FontId,
    icon_size: f32,
    fg: Color32,
    hover_fg: Option<Color32>,
    bg: Color32,
    hover_bg: Option<Color32>,
    border: Option<Color32>,
    hover_border: Option<Color32>,
    dashed: bool,
    height: f32,
    min_width: f32,
    pad_x: f32,
    corner: f32,
    tooltip: Option<&'a str>,
    enabled: bool,
    full_width: bool,
}

impl<'a> Btn<'a> {
    pub fn new(p: &Palette) -> Self {
        Self {
            icon: None,
            text: None,
            font: ui_font(design::TEXT_META),
            icon_size: 14.0,
            fg: p.text_secondary,
            hover_fg: Some(p.text_primary),
            bg: Color32::TRANSPARENT,
            hover_bg: Some(p.bg_surface_elevated),
            border: None,
            hover_border: None,
            dashed: false,
            height: 28.0,
            min_width: 28.0,
            pad_x: 8.0,
            corner: design::RADIUS_SM,
            tooltip: None,
            enabled: true,
            full_width: false,
        }
    }
    pub fn icon(mut self, icon: &'a str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn text(mut self, text: &'a str) -> Self {
        self.text = Some(text);
        self
    }
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }
    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = size;
        self
    }
    pub fn colors(mut self, fg: Color32, bg: Color32) -> Self {
        self.fg = fg;
        self.bg = bg;
        self
    }
    pub fn hover(mut self, fg: Option<Color32>, bg: Option<Color32>) -> Self {
        self.hover_fg = fg;
        self.hover_bg = bg;
        self
    }
    pub fn border(mut self, border: Color32) -> Self {
        self.border = Some(border);
        self
    }
    pub fn hover_border(mut self, border: Color32) -> Self {
        self.hover_border = Some(border);
        self
    }
    pub fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }
    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }
    pub fn pad_x(mut self, pad: f32) -> Self {
        self.pad_x = pad;
        self
    }
    pub fn corner(mut self, corner: f32) -> Self {
        self.corner = corner;
        self
    }
    pub fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let painter = ui.painter().clone();
        let icon_galley = self.icon.map(|icon| {
            painter.layout_no_wrap(icon.to_owned(), ui_font(self.icon_size), Color32::WHITE)
        });
        let text_galley = self
            .text
            .map(|text| painter.layout_no_wrap(text.to_owned(), self.font.clone(), Color32::WHITE));
        let gap = if icon_galley.is_some() && text_galley.is_some() {
            5.0
        } else {
            0.0
        };
        let content_w = icon_galley.as_ref().map_or(0.0, |g| g.size().x)
            + gap
            + text_galley.as_ref().map_or(0.0, |g| g.size().x);
        let pad = if self.text.is_some() { self.pad_x } else { 0.0 };
        let mut width = (content_w + pad * 2.0).max(self.min_width);
        if self.full_width {
            width = width.max(ui.available_width());
        }
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, self.height), sense);
        let hovered = self.enabled && response.hovered();
        let fade = |c: Color32| if self.enabled { c } else { alpha(c, 0.35) };
        let fg = fade(if hovered {
            self.hover_fg.unwrap_or(self.fg)
        } else {
            self.fg
        });
        let bg = if hovered {
            self.hover_bg.unwrap_or(self.bg)
        } else {
            self.bg
        };
        let border = if hovered {
            self.hover_border.or(self.border)
        } else {
            self.border
        };
        if ui.is_rect_visible(rect) {
            let r = radius(self.corner);
            painter.rect_filled(rect, r, bg);
            if let Some(border) = border {
                if self.dashed {
                    dashed_rect(&painter, rect.shrink(0.5), fade(border));
                } else {
                    painter.rect_stroke(
                        rect,
                        r,
                        Stroke::new(1.0, fade(border)),
                        StrokeKind::Inside,
                    );
                }
            }
            let mut x = rect.center().x - content_w / 2.0;
            if let Some(icon) = self.icon {
                let g = painter.layout_no_wrap(icon.to_owned(), ui_font(self.icon_size), fg);
                let pos = Pos2::new(x, rect.center().y - g.size().y / 2.0);
                x += g.size().x + gap;
                painter.galley(pos, g, fg);
            }
            if let Some(text) = self.text {
                let g = painter.layout_no_wrap(text.to_owned(), self.font.clone(), fg);
                painter.galley(Pos2::new(x, rect.center().y - g.size().y / 2.0), g, fg);
            }
        }
        let response = if self.enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        match self.tooltip {
            Some(tip) => response.on_hover_text(tip),
            None => response,
        }
    }
}

pub fn dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for pair in corners.windows(2) {
        painter.extend(egui::Shape::dashed_line(pair, stroke, 4.0, 3.0));
    }
}

/// `IconButton` de la barra superior (28×28, fondo al pasar el ratón).
pub fn icon_button(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let mut btn = Btn::new(p).icon(icon).tooltip(tooltip).enabled(enabled);
    if active {
        btn = btn
            .colors(p.accent_selection, p.accent_selection_soft)
            .hover(Some(p.accent_selection), Some(p.accent_selection_soft));
    }
    btn.show(ui)
}

/// `ControlButton` de la barra de simulación (borde + fondo elevado).
pub fn control_button(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    tooltip: &str,
    enabled: bool,
) -> Response {
    Btn::new(p)
        .icon(icon)
        .tooltip(tooltip)
        .enabled(enabled)
        .colors(p.text_secondary, p.bg_surface_elevated)
        .hover(Some(p.text_primary), Some(p.bg_surface_elevated))
        .border(p.border_subtle)
        .hover_border(p.border_strong)
        .show(ui)
}

/// Botón principal (fondo de acento, texto blanco).
pub fn primary_button(ui: &mut Ui, p: &Palette, icon: Option<&str>, text: &str) -> Response {
    let mut btn = Btn::new(p)
        .text(text)
        .font(bold_font(design::TEXT_META))
        .icon_size(12.0)
        .colors(Color32::WHITE, p.accent_selection)
        .hover(Some(Color32::WHITE), Some(alpha(p.accent_selection, 0.9)));
    if let Some(icon) = icon {
        btn = btn.icon(icon);
    }
    btn.show(ui)
}

/// Botón con borde sutil (p. ej. "Centrar en lienzo").
pub fn outline_button(ui: &mut Ui, p: &Palette, icon: Option<&str>, text: &str) -> Response {
    let mut btn = Btn::new(p)
        .text(text)
        .icon_size(12.0)
        .border(p.border_subtle)
        .hover_border(p.border_strong)
        .hover(Some(p.text_primary), Some(Color32::TRANSPARENT));
    if let Some(icon) = icon {
        btn = btn.icon(icon);
    }
    btn.show(ui)
}

/// Botón destructivo ("Eliminar").
pub fn danger_button(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    Btn::new(p)
        .icon(crate::icons::TRASH_2)
        .icon_size(12.0)
        .text(text)
        .colors(p.accent_reject, Color32::TRANSPARENT)
        .hover(Some(p.accent_reject), Some(p.accent_reject_soft))
        .border(alpha(p.accent_reject, 0.4))
        .show(ui)
}

/// Texto con espaciado entre letras (equivale a `tracking-[0.1em]`).
pub fn spaced(text: &str, font: FontId, color: Color32, spacing: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    job
}

/// `SectionTitle`: título a la izquierda y pista mono a la derecha.
pub fn section_title(ui: &mut Ui, p: &Palette, title: &str, hint: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(spaced(
            title,
            bold_font(design::TEXT_UI),
            p.text_secondary,
            0.0,
        ));
        if let Some(hint) = hint {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(hint)
                        .font(mono_font(design::TEXT_META))
                        .color(p.text_muted),
                );
            });
        }
    });
}

/// Etiqueta pequeña sobre un campo.
pub fn field_label(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(spaced(
        text,
        ui_font(design::TEXT_META),
        p.text_secondary,
        0.0,
    ));
}

/// Campo de texto con la altura y el fondo de la web.
/// `id` fija el foco al campo aunque cambie lo que se pinta antes (avisos, filas).
pub fn text_field(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    text: &mut String,
    mono: bool,
    width: f32,
    hint: &str,
) -> Response {
    let font = if mono {
        mono_font(design::TEXT_META)
    } else {
        ui_font(design::TEXT_META)
    };
    ui.add(
        egui::TextEdit::singleline(text)
            .id_salt(id)
            .font(font)
            .desired_width(width)
            .margin(egui::Margin::symmetric(8, 7))
            .hint_text(hint),
    )
}

/// Pastilla redondeada de estado (veredicto, "Válido", etc.).
pub fn pill(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, border: Color32) -> Response {
    let font = bold_font(design::TEXT_META);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), fg);
    let size = Vec2::new(galley.size().x + 16.0, 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        radius(design::RADIUS_PILL),
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
    response
}

/// Fila de menú (`MenuItem` de TopBar.tsx). Devuelve `true` si se pulsó.
pub fn menu_item(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    label: &str,
    shortcut: Option<&str>,
    hint: Option<&str>,
    enabled: bool,
) -> bool {
    let width = 248.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), sense);
    let hovered = enabled && response.hovered();
    let painter = ui.painter();
    if hovered {
        painter.rect_filled(rect, radius(design::RADIUS_SM), p.bg_surface_elevated);
    }
    let fade = |c: Color32| if enabled { c } else { alpha(c, 0.4) };
    let fg = fade(if hovered {
        p.text_primary
    } else {
        p.text_secondary
    });
    let mid = rect.center().y;
    painter.text(
        Pos2::new(rect.left() + 8.0, mid),
        Align2::LEFT_CENTER,
        icon,
        ui_font(design::TEXT_UI),
        fg,
    );
    painter.text(
        Pos2::new(rect.left() + 30.0, mid),
        Align2::LEFT_CENTER,
        label,
        ui_font(design::TEXT_META),
        fg,
    );
    let mut right = rect.right() - 8.0;
    if let Some(shortcut) = shortcut {
        let g = painter.layout_no_wrap(
            shortcut.to_owned(),
            mono_font(design::TEXT_META),
            p.text_muted,
        );
        let box_rect = Rect::from_min_size(
            Pos2::new(right - g.size().x - 8.0, mid - 8.0),
            Vec2::new(g.size().x + 8.0, 16.0),
        );
        painter.rect_stroke(
            box_rect,
            radius(4.0),
            Stroke::new(1.0, p.border_subtle),
            StrokeKind::Inside,
        );
        painter.galley(
            Pos2::new(box_rect.left() + 4.0, mid - g.size().y / 2.0),
            g,
            p.text_muted,
        );
        right = box_rect.left() - 6.0;
    }
    if let Some(hint) = hint {
        painter.text(
            Pos2::new(right, mid),
            Align2::RIGHT_CENTER,
            hint,
            ui_font(design::TEXT_META),
            p.text_muted,
        );
    }
    let clicked = response.clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Separador de menú.
pub fn menu_separator(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(248.0, 9.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, p.border_subtle),
    );
}

/// Separador vertical (`h-5 w-px`).
pub fn vsep(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(9.0, 20.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, p.border_subtle),
    );
}

/// Marco de "superficie" (tarjetas, pistas, avisos).
pub fn card(fill: Color32, border: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(radius(design::RADIUS_SM))
        .inner_margin(egui::Margin::symmetric(8, 6))
}
