//! Sistema de diseño compartido de Lexomata.
//!
//! Todo sale de `design/tokens.toml` y `design/ui.toml` en tiempo de compilación,
//! así que el escritorio nativo no puede divergir de esos archivos. La web usa los
//! mismos archivos vía `apps/web/src/styles/tokens.css` y
//! `apps/web/src/generated/ui.ts`, generados por este crate; el test
//! `web_in_sync` falla si se desincronizan.

/// Color sRGB no premultiplicado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// Sombra CSS `0 <y> <blur> <color>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub y: f32,
    pub blur: f32,
    pub color: Rgba,
}

/// Elemento de interfaz con nombre, atajo e icono Lucide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiItem {
    pub id: &'static str,
    pub label: &'static str,
    pub shortcut: &'static str,
    pub icon: &'static str,
}

/// Grupo del diálogo de atajos: `(teclas, descripción)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutGroup {
    pub title: &'static str,
    pub items: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/design.rs"));

/// Contenido exacto de `apps/web/src/styles/tokens.css`.
pub const WEB_TOKENS_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/tokens.css"));
/// Contenido exacto de `apps/web/src/generated/ui.ts`.
pub const WEB_UI_TS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui.ts"));

/// Paleta por id de tema (`dark`, `light`, `soft-light`) con el acento aplicado.
pub fn palette(theme: &str, accent: &str) -> Palette {
    let mut palette = match theme {
        "light" => LIGHT,
        "soft-light" => SOFT_LIGHT,
        _ => DARK,
    };
    if let Some((_, colors)) = ACCENTS.iter().find(|(id, _)| *id == accent) {
        palette.accent_selection = colors.accent_selection;
        palette.accent_selection_soft = colors.accent_selection_soft;
        palette.accent_selection_strong = colors.accent_selection_strong;
    }
    palette
}
