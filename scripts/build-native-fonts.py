#!/usr/bin/env python3
"""Genera las fuentes que embebe la app nativa (apps/desktop/assets/fonts).

La web usa @fontsource (Plus Jakarta Sans, JetBrains Mono) y lucide-react; aquí
convertimos exactamente esos mismos archivos a TTF (egui no lee woff2) y
recortamos la fuente de iconos de Lucide a los iconos que usa la interfaz.
Así ambas versiones dibujan la misma tipografía y los mismos iconos.

Requisitos: `pip install fonttools brotli` y `npm --prefix apps/web install`
(para node_modules/@fontsource) y el paquete npm `lucide-static` con la misma
versión que lucide-react:
    npm pack lucide-static@<versión de lucide-react> && tar xf lucide-static-*.tgz

Uso: python scripts/build-native-fonts.py [ruta/a/lucide-static/package]
Después: cargo build -p lexomata-native
"""
import json
import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
FONTSOURCE = ROOT / "apps/web/node_modules/@fontsource"
OUT = ROOT / "apps/desktop/assets/fonts"
ICONS_RS = ROOT / "apps/desktop/src/icons.rs"
UI_TOML = ROOT / "design/ui.toml"

TEXT_FONTS = {
    "PlusJakartaSans-Regular.ttf": "plus-jakarta-sans/files/plus-jakarta-sans-latin-400-normal.woff2",
    "PlusJakartaSans-SemiBold.ttf": "plus-jakarta-sans/files/plus-jakarta-sans-latin-600-normal.woff2",
    "JetBrainsMono-Medium.ttf": "jetbrains-mono/files/jetbrains-mono-latin-500-normal.woff2",
    "JetBrainsMono-Greek.ttf": "jetbrains-mono/files/jetbrains-mono-greek-500-normal.woff2",
}

# Iconos que usa la web (lucide-react) + los que referencia design/ui.toml.
ICONS = """
alert-triangle arrow-left-right arrow-right bookmark-plus check check-circle-2
chevron-down chevron-left chevron-right chevron-up circle-dot circle-plus cloud
cloud-off copy cpu download eraser file-json file-plus-2 flag flask-conical
folder-open history image keyboard layers loader-2 log-out maximize-2 minimize-2
moon mouse-pointer-2 move network panel-right pause pencil play plus redo-2
refresh-cw rotate-ccw save sigma sliders-horizontal sun sun-dim table-2 trash-2
undo-2 upload wand-2 x zap zoom-in zoom-out
""".split()


def main() -> None:
    lucide = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("lucide-static/package")
    OUT.mkdir(parents=True, exist_ok=True)

    for name, src in TEXT_FONTS.items():
        font = TTFont(FONTSOURCE / src)
        font.flavor = None
        font.save(OUT / name)
        print(f"  {name}")

    names = set(ICONS) | set(re.findall(r'icon\s*=\s*"([a-z0-9-]+)"', UI_TOML.read_text("utf-8")))
    codepoints = json.loads((lucide / "font/codepoints.json").read_text("utf-8"))
    missing = sorted(n for n in names if n not in codepoints)
    if missing:
        sys.exit(f"Iconos no encontrados en Lucide: {missing}")
    chosen = {n: codepoints[n] for n in sorted(names)}

    options = subset.Options()
    options.notdef_outline = True
    options.name_IDs = ["*"]
    font = TTFont(lucide / "font/lucide.ttf")
    # Su tabla GSUB (ligaduras por nombre) viene corrupta y no la necesitamos:
    # la app usa los códigos Unicode directamente.
    for tag in ("GSUB", "GPOS", "GDEF"):
        if tag in font:
            del font[tag]
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=list(chosen.values()))
    subsetter.subset(font)
    font.save(OUT / "lucide-subset.ttf")
    print(f"  lucide-subset.ttf ({len(chosen)} iconos)")

    lines = [
        "// GENERADO por scripts/build-native-fonts.py: no editar a mano.",
        "// Códigos de la fuente de iconos Lucide (misma versión que lucide-react en la web).",
        "#![allow(dead_code)]",
        "",
        "/// Devuelve el carácter del icono Lucide con ese nombre (kebab-case, como en design/ui.toml).",
        "pub fn by_name(name: &str) -> &'static str {",
        "    match name {",
    ]
    for n, cp in chosen.items():
        lines.append(f'        "{n}" => "\\u{{{cp:x}}}",')
    lines += ['        _ => "?",', "    }", "}", ""]
    for n, cp in chosen.items():
        const = n.upper().replace("-", "_")
        lines.append(f"pub const {const}: &str = \"\\u{{{cp:x}}}\";")
    ICONS_RS.write_text("\n".join(lines) + "\n", "utf-8")
    print(f"  {ICONS_RS.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
