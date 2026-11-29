//! Genera desde `design/*.toml`:
//! - `design.rs`: constantes Rust para el escritorio nativo.
//! - `tokens.css` y `ui.ts`: los archivos de la web (se comparan/copian con
//!   `tests/web_in_sync.rs`).

use std::fmt::Write as _;
use std::path::PathBuf;
use toml::{Table, Value};

fn main() {
    let root =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("../../design");
    let tokens_path = root.join("tokens.toml");
    let ui_path = root.join("ui.toml");
    println!("cargo:rerun-if-changed={}", tokens_path.display());
    println!("cargo:rerun-if-changed={}", ui_path.display());

    let tokens: Table = read(&tokens_path);
    let ui: Table = read(&ui_path);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());

    write(&out.join("tokens.css"), &tokens_css(&tokens));
    write(&out.join("ui.ts"), &ui_ts(&ui));
    let mut rust = tokens_rs(&tokens);
    rust.push_str(&ui_rs(&ui));
    write(&out.join("design.rs"), &rust);
}

fn read(path: &PathBuf) -> Table {
    let text =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("leer {}: {e}", path.display()));
    text.parse()
        .unwrap_or_else(|e| panic!("TOML inválido en {}: {e}", path.display()))
}

fn write(path: &PathBuf, text: &str) {
    std::fs::write(path, text).unwrap_or_else(|e| panic!("escribir {}: {e}", path.display()));
}

fn table<'a>(t: &'a Table, key: &str) -> &'a Table {
    t.get(key)
        .and_then(Value::as_table)
        .unwrap_or_else(|| panic!("falta la tabla [{key}]"))
}

fn str_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        other => panic!("valor no soportado: {other}"),
    }
}

fn snake(key: &str) -> String {
    key.replace('-', "_")
}

fn upper(key: &str) -> String {
    snake(key).to_uppercase()
}

// ---------------------------------------------------------------- CSS ----

const HEADER_CSS: &str = "/* GENERADO desde design/tokens.toml: no editar a mano.\n   Regenerar: npm run design:gen  (o LEXOMATA_BLESS=1 cargo test -p lexomata-design) */\n";

fn css_block(out: &mut String, selector: &str, vars: &[(String, String)], scheme: Option<&str>) {
    let _ = writeln!(out, "{selector} {{");
    if let Some(scheme) = scheme {
        let _ = writeln!(out, "  color-scheme: {scheme};\n");
    }
    for (k, v) in vars {
        let _ = writeln!(out, "  --{k}: {v};");
    }
    out.push_str("}\n");
}

fn theme_vars(theme: &Table) -> Vec<(String, String)> {
    theme
        .iter()
        .filter(|(k, _)| k.as_str() != "color-scheme")
        .map(|(k, v)| (k.clone(), str_of(v)))
        .collect()
}

fn tokens_css(tokens: &Table) -> String {
    let fonts = table(tokens, "fonts");
    let radius = table(tokens, "radius");
    let motion = table(tokens, "motion");
    let themes = table(tokens, "themes");
    let accents = table(tokens, "accents");

    let mut out = String::from(HEADER_CSS);
    for (name, theme) in themes {
        let theme = theme.as_table().unwrap_or_else(|| panic!("tema {name}"));
        let scheme = theme.get("color-scheme").map(str_of);
        if name == "dark" {
            let mut base = theme_vars(theme);
            base.push((
                "font-ui".into(),
                format!(
                    "'{}', {}",
                    str_of(&fonts["ui"]),
                    str_of(&fonts["ui-fallback"])
                ),
            ));
            base.push((
                "font-mono".into(),
                format!(
                    "'{}', {}",
                    str_of(&fonts["mono"]),
                    str_of(&fonts["mono-fallback"])
                ),
            ));
            for (k, v) in radius {
                base.push((format!("radius-{k}"), format!("{}px", str_of(v))));
            }
            for (k, v) in table(tokens, "type") {
                base.push((format!("font-size-{k}"), format!("{}px", str_of(v))));
            }
            for (k, v) in motion {
                let value = if k.starts_with("duration") {
                    format!("{}ms", str_of(v))
                } else {
                    str_of(v)
                };
                base.push((k.clone(), value));
            }
            css_block(&mut out, ":root", &base, scheme.as_deref());
        } else {
            out.push('\n');
            css_block(
                &mut out,
                &format!(":root[data-theme='{name}']"),
                &theme_vars(theme),
                scheme.as_deref(),
            );
        }
    }
    for (name, accent) in accents {
        if name == "cobalt" {
            continue; // el tema base ya usa cobalt
        }
        let accent = accent.as_table().unwrap_or_else(|| panic!("acento {name}"));
        out.push('\n');
        css_block(
            &mut out,
            &format!(":root[data-accent='{name}']"),
            &theme_vars(accent),
            None,
        );
    }
    out
}

// ----------------------------------------------------------- Rust tokens --

fn parse_color(text: &str) -> [u8; 4] {
    let t = text.trim();
    if let Some(hex) = t.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16).unwrap_or_else(|_| panic!("color {t}"));
        return [(n >> 16) as u8, (n >> 8) as u8, n as u8, 255];
    }
    if let Some(inner) = t.strip_prefix("rgba(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<f64> = inner
            .split(',')
            .map(|p| p.trim().parse().unwrap_or_else(|_| panic!("color {t}")))
            .collect();
        return [
            parts[0] as u8,
            parts[1] as u8,
            parts[2] as u8,
            (parts[3] * 255.0).round() as u8,
        ];
    }
    panic!("color no soportado: {t}");
}

/// `0 18px 48px rgba(...)` -> (y, blur, color)
fn parse_shadow(text: &str) -> (f32, f32, [u8; 4]) {
    let (dims, color) = text.split_at(text.find("rgba").unwrap_or_else(|| panic!("sombra {text}")));
    let nums: Vec<f32> = dims
        .split_whitespace()
        .map(|d| d.trim_end_matches("px").parse().unwrap_or(0.0))
        .collect();
    (nums[1], nums[2], parse_color(color))
}

fn rgba(c: [u8; 4]) -> String {
    format!("Rgba::new({}, {}, {}, {})", c[0], c[1], c[2], c[3])
}

fn tokens_rs(tokens: &Table) -> String {
    let themes = table(tokens, "themes");
    let dark = table(themes, "dark");
    let color_keys: Vec<&String> = dark
        .keys()
        .filter(|k| k.as_str() != "color-scheme" && !k.starts_with("shadow"))
        .collect();

    let mut out = String::from("// GENERADO por build.rs desde design/tokens.toml.\n\n");
    out.push_str(
        "/// Paleta completa de un tema (los nombres son los de `tokens.css` en snake_case).\n",
    );
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq)]\npub struct Palette {\n    pub dark: bool,\n",
    );
    for k in &color_keys {
        let _ = writeln!(out, "    /// `--{k}`\n    pub {}: Rgba,", snake(k));
    }
    out.push_str("    pub shadow_panel: Shadow,\n    pub shadow_float: Shadow,\n}\n\n");

    for (name, theme) in themes {
        let theme = theme.as_table().unwrap_or_else(|| panic!("tema {name}"));
        let get = |k: &str| {
            theme
                .get(k)
                .or_else(|| dark.get(k))
                .map(str_of)
                .unwrap_or_else(|| panic!("{name}.{k}"))
        };
        let _ = writeln!(
            out,
            "/// Tema `{name}`.\npub const {}: Palette = Palette {{",
            upper(name)
        );
        let _ = writeln!(out, "    dark: {},", get("color-scheme") == "dark");
        for k in &color_keys {
            let _ = writeln!(out, "    {}: {},", snake(k), rgba(parse_color(&get(k))));
        }
        for k in ["shadow-panel", "shadow-float"] {
            let (y, blur, c) = parse_shadow(&get(k));
            let _ = writeln!(
                out,
                "    {}: Shadow {{ y: {y:?}, blur: {blur:?}, color: {} }},",
                snake(k),
                rgba(c)
            );
        }
        out.push_str("};\n\n");
    }

    out.push_str("/// Colores de un acento de selección.\n#[derive(Debug, Clone, Copy, PartialEq)]\npub struct AccentColors {\n    pub accent_selection: Rgba,\n    pub accent_selection_soft: Rgba,\n    pub accent_selection_strong: Rgba,\n}\n\n");
    let accents = table(tokens, "accents");
    out.push_str("/// Acentos disponibles en Preferencias, en orden: `(id, colores)`.\npub const ACCENTS: &[(&str, AccentColors)] = &[\n");
    for (name, accent) in accents {
        let a = accent.as_table().unwrap_or_else(|| panic!("acento {name}"));
        let c = |k: &str| rgba(parse_color(&str_of(&a[k])));
        let _ = writeln!(
            out,
            "    ({name:?}, AccentColors {{ accent_selection: {}, accent_selection_soft: {}, accent_selection_strong: {} }}),",
            c("accent-selection"), c("accent-selection-soft"), c("accent-selection-strong")
        );
    }
    out.push_str("];\n\n");

    for (section, prefix) in [("radius", "RADIUS_"), ("type", "TEXT_"), ("layout", "")] {
        for (k, v) in table(tokens, section) {
            let _ = writeln!(
                out,
                "pub const {prefix}{}: f32 = {}.0;",
                upper(k),
                str_of(v)
            );
        }
    }
    let motion = table(tokens, "motion");
    for k in ["duration-fast", "duration-normal"] {
        let _ = writeln!(
            out,
            "pub const {}_MS: u64 = {};",
            upper(k),
            str_of(&motion[k])
        );
    }
    let fonts = table(tokens, "fonts");
    let _ = writeln!(out, "pub const FONT_UI: &str = {:?};", str_of(&fonts["ui"]));
    let _ = writeln!(
        out,
        "pub const FONT_MONO: &str = {:?};\n",
        str_of(&fonts["mono"])
    );
    out
}

// -------------------------------------------------------------- UI (TS) ---

fn json(v: &Value) -> String {
    match v {
        Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
        Value::Integer(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Boolean(b) => b.to_string(),
        Value::Array(items) => {
            let inner: Vec<String> = items.iter().map(json).collect();
            format!("[{}]", inner.join(", "))
        }
        Value::Table(t) => {
            let inner: Vec<String> = t
                .iter()
                .map(|(k, v)| format!("{}: {}", ts_key(k), json(v)))
                .collect();
            format!("{{ {} }}", inner.join(", "))
        }
        Value::Datetime(d) => format!("{:?}", d.to_string()),
    }
}

fn ts_key(k: &str) -> String {
    if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        k.to_owned()
    } else {
        format!("{k:?}")
    }
}

fn camel(k: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for c in k.chars() {
        if c == '_' || c == '-' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn ui_ts(ui: &Table) -> String {
    let mut out = String::from("// GENERADO desde design/ui.toml: no editar a mano.\n// Regenerar: npm run design:gen  (o LEXOMATA_BLESS=1 cargo test -p lexomata-design)\n\n");
    for (key, value) in ui {
        let name = upper(key);
        match value {
            Value::Array(items) => {
                out.push_str(&format!("export const {name} = [\n"));
                for item in items {
                    out.push_str(&format!("  {},\n", json(item)));
                }
                out.push_str("] as const;\n\n");
            }
            Value::Table(t) => {
                out.push_str(&format!("export const {name} = {{\n"));
                for (k, v) in t {
                    out.push_str(&format!("  {}: {},\n", ts_key(&camel(k)), json(v)));
                }
                out.push_str("} as const;\n\n");
            }
            other => out.push_str(&format!("export const {name} = {};\n\n", json(other))),
        }
    }
    out.push_str("export type ToolId = (typeof TOOLS)[number]['id'];\nexport type InspectorTabId = (typeof INSPECTOR_TABS)[number]['id'];\nexport type CommandId = (typeof COMMANDS)[number]['id'];\n");
    out
}

// ------------------------------------------------------------ UI (Rust) ---

fn s(v: &Value) -> String {
    format!("{:?}", str_of(v))
}

fn ui_rs(ui: &Table) -> String {
    let mut out = String::from(
        "// GENERADO por build.rs desde design/ui.toml.\n\npub mod ui {\n    use super::*;\n\n",
    );
    let entries = |key: &str| {
        ui.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };

    out.push_str("    pub const TOOLS: &[UiItem] = &[\n");
    for t in entries("tools") {
        let _ = writeln!(
            out,
            "        UiItem {{ id: {}, label: {}, shortcut: {}, icon: {} }},",
            s(&t["id"]),
            s(&t["label"]),
            s(&t["shortcut"]),
            s(&t["icon"])
        );
    }
    out.push_str("    ];\n    pub const VIEW_ACTIONS: &[UiItem] = &[\n");
    for t in entries("view_actions") {
        let _ = writeln!(
            out,
            "        UiItem {{ id: {}, label: {}, shortcut: {}, icon: {} }},",
            s(&t["id"]),
            s(&t["label"]),
            s(&t["shortcut"]),
            s(&t["icon"])
        );
    }
    out.push_str("    ];\n    pub const INSPECTOR_TABS: &[UiItem] = &[\n");
    for t in entries("inspector_tabs") {
        let _ = writeln!(
            out,
            "        UiItem {{ id: {}, label: {}, shortcut: \"\", icon: {} }},",
            s(&t["id"]),
            s(&t["label"]),
            s(&t["icon"])
        );
    }
    out.push_str(
        "    ];\n    /// Paleta de comandos (Ctrl+K), en el orden en que se listan.\n    pub const COMMANDS: &[UiItem] = &[\n",
    );
    for t in entries("commands") {
        let _ = writeln!(
            out,
            "        UiItem {{ id: {}, label: {}, shortcut: {}, icon: {} }},",
            s(&t["id"]),
            s(&t["label"]),
            s(&t["shortcut"]),
            s(&t["icon"])
        );
    }
    out.push_str("    ];\n");

    let sim = table(ui, "simulation");
    let _ = writeln!(out, "    pub const SIM_DEFAULT_MS: u64 = {};\n    pub const SIM_MIN_MS: u64 = {};\n    pub const SIM_MAX_MS: u64 = {};", str_of(&sim["default_ms"]), str_of(&sim["min_ms"]), str_of(&sim["max_ms"]));
    out.push_str("    pub const SIM_SPEEDS: &[(&str, u64)] = &[\n");
    for sp in sim
        .get("speeds")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let _ = writeln!(out, "        ({}, {}),", s(&sp["label"]), str_of(&sp["ms"]));
    }
    out.push_str("    ];\n\n    pub const SHORTCUT_GROUPS: &[ShortcutGroup] = &[\n");
    for g in entries("shortcut_groups") {
        let _ = writeln!(
            out,
            "        ShortcutGroup {{\n            title: {},\n            items: &[",
            s(&g["title"])
        );
        for it in g["items"].as_array().cloned().unwrap_or_default() {
            let _ = writeln!(
                out,
                "                ({}, {}),",
                s(&it["keys"]),
                s(&it["label"])
            );
        }
        out.push_str("            ],\n        },\n");
    }
    out.push_str("    ];\n\n    /// Textos de `[strings]`.\n    pub mod strings {\n");
    for (k, v) in table(ui, "strings") {
        let _ = writeln!(out, "        pub const {}: &str = {};", upper(k), s(v));
    }
    out.push_str("    }\n}\n");
    out
}
