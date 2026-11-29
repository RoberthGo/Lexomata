//! Tema del escritorio: colores, radios y tipografías salen de `lexomata-design`
//! (design/tokens.toml), la misma fuente que genera `tokens.css` en la web.

use eframe::egui::{
    self, epaint::Shadow, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Stroke, TextStyle,
};
use lexomata_design as design;
use std::sync::Arc;

/// Temas disponibles, en el orden en que los recorre el botón "Cambiar tema".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeId {
    Dark,
    SoftLight,
    Light,
}

impl ThemeId {
    pub const ALL: [ThemeId; 3] = [ThemeId::Dark, ThemeId::SoftLight, ThemeId::Light];

    pub fn id(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::SoftLight => "soft-light",
            Self::Light => "light",
        }
    }

    pub fn label(self) -> &'static str {
        use design::ui::strings::*;
        match self {
            Self::Dark => THEME_DARK,
            Self::SoftLight => THEME_SOFT_LIGHT,
            Self::Light => THEME_LIGHT,
        }
    }

    /// Mismo ciclo que `useTheme.toggleTheme`: oscuro → claro suave → claro.
    pub fn next(self) -> Self {
        match self {
            Self::Dark => Self::SoftLight,
            Self::SoftLight => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Dark => crate::icons::MOON,
            Self::SoftLight => crate::icons::SUN_DIM,
            Self::Light => crate::icons::SUN,
        }
    }
}

/// Acentos de "Personalizar interfaz" (mismos ids y nombres que la web).
pub const ACCENTS: [(&str, &str); 4] = [
    ("cobalt", "Cobalto"),
    ("emerald", "Esmeralda"),
    ("amber", "Ámbar"),
    ("slate", "Pizarra"),
];

/// Paleta en tipos de egui. Los nombres son los de las variables CSS.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg_canvas: Color32,
    pub bg_dot_grid: Color32,
    pub bg_surface: Color32,
    pub bg_surface_elevated: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent_selection: Color32,
    pub accent_selection_soft: Color32,
    pub accent_active: Color32,
    pub accent_active_soft: Color32,
    pub accent_accept: Color32,
    pub accent_accept_soft: Color32,
    pub accent_reject: Color32,
    pub accent_reject_soft: Color32,
    pub accent_warning: Color32,
    pub accent_warning_soft: Color32,
    pub accent_epsilon: Color32,
    pub accent_epsilon_soft: Color32,
    pub shadow_panel: Shadow,
    pub shadow_float: Shadow,
}

fn color(c: design::Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

fn shadow(s: design::Shadow) -> Shadow {
    Shadow {
        offset: [0, s.y.clamp(0.0, 127.0) as i8],
        blur: s.blur.clamp(0.0, 255.0) as u8,
        spread: 0,
        color: color(s.color),
    }
}

impl Palette {
    pub fn new(theme: ThemeId, accent: &str) -> Self {
        let p = design::palette(theme.id(), accent);
        Self {
            dark: p.dark,
            bg_canvas: color(p.bg_canvas),
            bg_dot_grid: color(p.bg_dot_grid),
            bg_surface: color(p.bg_surface),
            bg_surface_elevated: color(p.bg_surface_elevated),
            border_subtle: color(p.border_subtle),
            border_strong: color(p.border_strong),
            text_primary: color(p.text_primary),
            text_secondary: color(p.text_secondary),
            text_muted: color(p.text_muted),
            accent_selection: color(p.accent_selection),
            accent_selection_soft: color(p.accent_selection_soft),
            accent_active: color(p.accent_active),
            accent_active_soft: color(p.accent_active_soft),
            accent_accept: color(p.accent_accept),
            accent_accept_soft: color(p.accent_accept_soft),
            accent_reject: color(p.accent_reject),
            accent_reject_soft: color(p.accent_reject_soft),
            accent_warning: color(p.accent_warning),
            accent_warning_soft: color(p.accent_warning_soft),
            accent_epsilon: color(p.accent_epsilon),
            accent_epsilon_soft: color(p.accent_epsilon_soft),
            shadow_panel: shadow(p.shadow_panel),
            shadow_float: shadow(p.shadow_float),
        }
    }
}

/// Color con la opacidad multiplicada (equivale a `color/40` en Tailwind).
pub fn alpha(c: Color32, factor: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * factor).round() as u8)
}

pub fn radius(px: f32) -> CornerRadius {
    CornerRadius::same(px.clamp(0.0, 255.0) as u8)
}

pub const MONO: FontFamily = FontFamily::Monospace;

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, MONO)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, bold())
}

/// Plus Jakarta Sans + JetBrains Mono (las de @fontsource en la web) e iconos Lucide.
/// Los generan `scripts/build-native-fonts.py`.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let data: [(&str, &'static [u8]); 5] = [
        (
            "jakarta",
            include_bytes!("../assets/fonts/PlusJakartaSans-Regular.ttf"),
        ),
        (
            "jakarta-semibold",
            include_bytes!("../assets/fonts/PlusJakartaSans-SemiBold.ttf"),
        ),
        (
            "jetbrains-mono",
            include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
        ),
        (
            "jetbrains-mono-greek",
            include_bytes!("../assets/fonts/JetBrainsMono-Greek.ttf"),
        ),
        (
            "lucide",
            include_bytes!("../assets/fonts/lucide-subset.ttf"),
        ),
    ];
    for (name, bytes) in data {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    // Las fuentes por defecto de egui quedan como respaldo (flechas, símbolos).
    let defaults_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let defaults_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &str, rest: &[String]| -> Vec<String> {
        // Lucide antes que Hack: Hack trae glifos Powerline en la misma zona privada
        // (U+E0A0…) y taparía iconos. Hack cubre flechas y símbolos que faltan en
        // los subconjuntos latinos; el resto de fuentes de egui quedan de respaldo.
        let mut list = vec![
            first.to_owned(),
            "jetbrains-mono-greek".to_owned(),
            "lucide".to_owned(),
            "Hack".to_owned(),
        ];
        list.extend(rest.iter().filter(|f| f.as_str() != "Hack").cloned());
        list
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain("jakarta", &defaults_prop));
    fonts
        .families
        .insert(bold(), chain("jakarta-semibold", &defaults_prop));
    fonts.families.insert(
        FontFamily::Monospace,
        chain("jetbrains-mono", &defaults_mono),
    );
    ctx.set_fonts(fonts);
}

/// Aplica la paleta y las medidas de la web a los widgets de egui.
pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut style = (*ctx.global_style()).clone();
    style.text_styles = [
        (TextStyle::Small, ui_font(design::TEXT_META)),
        (TextStyle::Body, ui_font(design::TEXT_META)),
        (TextStyle::Button, ui_font(design::TEXT_META)),
        (TextStyle::Heading, bold_font(design::TEXT_UI)),
        (TextStyle::Monospace, mono_font(design::TEXT_META)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.interact_size = egui::vec2(28.0, 28.0);
    style.spacing.menu_margin = egui::Margin::same(4);
    style.spacing.window_margin = egui::Margin::same(16);

    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let sm = radius(design::RADIUS_SM);
    v.override_text_color = None;
    v.panel_fill = p.bg_surface;
    v.window_fill = p.bg_surface;
    v.window_stroke = Stroke::new(1.0, p.border_subtle);
    v.window_corner_radius = radius(design::RADIUS_LG);
    v.menu_corner_radius = radius(design::RADIUS_MD);
    v.window_shadow = p.shadow_panel;
    v.popup_shadow = p.shadow_float;
    v.extreme_bg_color = p.bg_surface_elevated;
    v.text_edit_bg_color = Some(p.bg_surface_elevated);
    v.faint_bg_color = p.bg_surface_elevated;
    v.code_bg_color = p.bg_surface_elevated;
    v.hyperlink_color = p.accent_selection;
    v.warn_fg_color = p.accent_warning;
    v.error_fg_color = p.accent_reject;
    v.selection.bg_fill = alpha(p.accent_selection, 0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent_selection);
    v.text_cursor.stroke = Stroke::new(1.5, p.accent_selection);

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.bg_surface;
    w.noninteractive.weak_bg_fill = p.bg_surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    w.noninteractive.corner_radius = sm;

    // Botones "fantasma" como en la web: sin fondo hasta pasar el ratón.
    w.inactive.bg_fill = p.bg_surface_elevated;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    w.inactive.corner_radius = sm;
    w.inactive.expansion = 0.0;

    w.hovered.bg_fill = p.bg_surface_elevated;
    w.hovered.weak_bg_fill = p.bg_surface_elevated;
    w.hovered.bg_stroke = Stroke::new(1.0, p.border_strong);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    w.hovered.corner_radius = sm;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = p.bg_surface_elevated;
    w.active.weak_bg_fill = p.bg_surface_elevated;
    w.active.bg_stroke = Stroke::new(1.0, p.accent_selection);
    w.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    w.active.corner_radius = sm;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.bg_surface_elevated;
    w.open.weak_bg_fill = p.bg_surface_elevated;
    w.open.bg_stroke = Stroke::new(1.0, p.border_subtle);
    w.open.fg_stroke = Stroke::new(1.0, p.text_primary);
    w.open.corner_radius = sm;

    style.visuals = v;
    ctx.set_global_style(style);
}
