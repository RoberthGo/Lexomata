# Lexomata nativo (egui)

Frontend de escritorio en Rust puro, sin WebView. Usa `lexomata-core` (motor) y
`lexomata-editor` (edición, historial, geometría, layout) **exactamente igual que
la web**, así que no contiene lógica de dominio propia. Ver `specs/11-NATIVE-DESKTOP-AND-PARITY.md`.

```powershell
cargo run -p lexomata-native                 # debug
cargo run -p lexomata-native -- archivo.lexo # abrir un proyecto
cargo build -p lexomata-native --release     # target/release/lexomata.exe
```

Regla: si una pantalla necesita calcular algo sobre el proyecto (nombres, geometría,
validación…), se añade a `lexomata-editor`/`lexomata-core` y se usa desde aquí y desde la web.

## Misma interfaz que la web

- `src/app.rs` → `TopBar.tsx`, `SimulationBar.tsx`, diálogos y avisos.
- `src/canvas.rs` → `GraphCanvas.tsx` y `Dock.tsx`.
- `src/inspector.rs` → `Inspector.tsx`.
- `src/widgets.rs` → los botones, menús y pastillas comunes (`IconButton`, `ControlButton`, `MenuItem`, `SectionTitle`…).
- Colores, medidas, textos, atajos e iconos se leen de `lexomata-design`, que se genera desde `design/*.toml`. No se escriben aquí a mano.
- `assets/fonts/` y `src/icons.rs` los genera `python scripts/build-native-fonts.py <lucide-static/package>`, con los mismos archivos de `@fontsource` y Lucide que usa la web. Añade allí cualquier icono nuevo.
