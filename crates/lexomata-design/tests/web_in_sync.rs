//! La web debe usar exactamente lo generado desde `design/`.
//! Tras editar `design/*.toml`: `LEXOMATA_BLESS=1 cargo test -p lexomata-design`
//! (o `npm run design:gen`) y commitear los archivos de la web.

use std::path::{Path, PathBuf};

fn web(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/web/src")
        .join(path)
}

fn check(path: &str, expected: &str) {
    let file = web(path);
    if std::env::var_os("LEXOMATA_BLESS").is_some() {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).expect("crear carpeta");
        }
        std::fs::write(&file, expected).expect("escribir archivo generado");
        return;
    }
    let actual = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        actual == expected,
        "{} no coincide con design/. Ejecuta `npm run design:gen` y commitea el resultado.",
        file.display()
    );
}

#[test]
fn tokens_css_matches_design() {
    check("styles/tokens.css", lexomata_design::WEB_TOKENS_CSS);
}

#[test]
fn ui_ts_matches_design() {
    check("generated/ui.ts", lexomata_design::WEB_UI_TS);
}

#[test]
fn every_accent_and_theme_resolves() {
    for theme in ["dark", "light", "soft-light"] {
        for (accent, colors) in lexomata_design::ACCENTS {
            let palette = lexomata_design::palette(theme, accent);
            assert_eq!(palette.accent_selection, colors.accent_selection);
        }
    }
    assert!(lexomata_design::palette("dark", "cobalt").dark);
    assert!(!lexomata_design::palette("light", "cobalt").dark);
}
