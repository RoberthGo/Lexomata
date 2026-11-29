# 11 — Escritorio Nativo (egui) y Paridad Web ↔ Escritorio

> **Estado:** Aprobada (2026-11-28). Rob eligió migrar la lógica de edición TS a `lexomata-editor`. Fases 8.0, 8.1 (núcleo) y 8.4 (prototipo) implementadas; ver §10.
> **Objetivo:** añadir `apps/desktop` (Rust + egui/eframe) para Windows sin WebView2, manteniendo Web, PWA y APK (Tauri) tal como están, y garantizar que **ambas interfaces se comporten exactamente igual** sin depender de disciplina manual.

---

## 1. Principio rector

> **La paridad se garantiza por construcción, no por revisión.**

Todo lo que pueda divergir entre frontends se mueve a una de tres fuentes únicas:

| Fuente única | Qué contiene | Cómo la consume la Web | Cómo la consume egui |
| :--- | :--- | :--- | :--- |
| **Crates Rust** (`lexomata-core` + nuevo `lexomata-editor`) | Lógica formal, edición, undo/redo, geometría, layout, import/export | WASM (`lexomata-wasm`) | Dependencia directa de Cargo |
| **Catálogo de diseño** (`design/`) | Colores, radios, tamaños, tipografía, animaciones, atajos, textos | Archivos generados (`tokens.css`, `shortcuts.ts`, `strings.ts`) | Módulos Rust generados en compilación |
| **Fixtures de paridad** (`fixtures/`) | Proyectos `.lexo`, guiones de acciones y resultados dorados | Vitest + Playwright | `cargo test` + `egui_kittest` |

Las UIs quedan como **capas finas**: dibujan el estado y traducen eventos (clic, tecla) en **acciones con nombre**. Nada más.

---

## 2. Diagnóstico del código actual (rama `dev`, 2026-11-28)

`lexomata-core` ya cumple la regla de oro para la parte formal (validación, simulación AFD/AFN/AFN-ε/MT, conversión, minimización, `.jff`). Pero hay **lógica de dominio en TypeScript** que egui tendría que reescribir, y ahí es donde nacerían las divergencias:

| Archivo TS | Lógica que contiene | Riesgo si se duplica en egui |
| :--- | :--- | :--- |
| `apps/web/src/model/project.ts` (~20 KB) | `createProject`, `addState`, `addTransition`, `nextStateLabel`, `pasteSubgraph`, `removeStates`, `invertEdgeGroup`, `reassignEdgeGroup`, `markInitial`, `toggleAccepting`, `setFaStrictMode`, `groupedLabel`, `effectiveAlphabet`, **`normalizeProject`** (re-implementa la validación de esquema que ya hace `serde`) | Alto: nombres `q0..qn`, ids, agrupación de etiquetas y normalización de archivos distintos |
| `apps/web/src/state/useProjectStore.ts` | Historial undo/redo (límite 60, coalescencia, transacciones de arrastre), autoguardado | Alto: deshacer se comportaría distinto |
| `apps/web/src/utils/geometry.ts` | `NODE_RADIUS`, `GRID_SIZE`, Bézier, self-loops, `fitCamera`, `clampZoom` | Alto: aristas y bucles dibujados distinto |
| `apps/web/src/utils/layout.ts` | Layout `layered` y `circular` | Medio |
| `apps/web/src/utils/exporters.ts` | SVG, TikZ, paletas de exportación (duplican colores de `tokens.css`) | Alto: exportaciones distintas por plataforma |
| `state/useFaSimulation.ts`, `useTuringSimulation.ts` | Reproductor (velocidades `[900,650,420,220]`, firma estructural para invalidar) | Medio |
| `styles/tokens.css`, `state/useUiPrefs.ts` | Temas dark/light/soft-light, acentos, densidad | Medio (visual) |
| `components/ShortcutsDialog.tsx` + handlers en `App.tsx` | Atajos y textos de la UI | Medio |

Además `crates/lexomata-wasm` expone funciones `&str → String` (JSON). Eso sigue sirviendo; egui simplemente llamará a las funciones Rust sin serializar.

---

## 3. Arquitectura objetivo

```text
crates/
├── lexomata-core/        # (existe) lógica formal pura. Sin cambios de alcance.
├── lexomata-editor/      # (NUEVO) modelo de edición, puro Rust, sin UI
│   ├── actions.rs        # enum Action: todas las intenciones del usuario con nombre
│   ├── commands.rs       # apply(project, Command) -> Result<project, EngineError>
│   ├── history.rs        # Undo/redo, coalescencia, transacciones (port de useProjectStore)
│   ├── normalize.rs      # Carga tolerante de .lexo + migraciones de schemaVersion
│   ├── geometry.rs       # Bézier, self-loops, hit-testing, cámara, bounds (port de geometry.ts)
│   ├── layout.rs         # layered / circular (port de layout.ts)
│   ├── player.rs         # Reproductor de simulación (velocidades, avanzar/retroceder)
│   └── export/           # svg.rs, tikz.rs (port de exporters.ts); PNG = rasterizar el SVG
├── lexomata-design/      # (NUEVO) tokens, atajos y textos generados desde design/
├── lexomata-wasm/        # (existe) añade los bindings de lexomata-editor
apps/
├── web/                  # React: llama a lexomata-editor vía WASM, borra la lógica TS duplicada
└── desktop/              # (NUEVO) eframe/egui, depende de editor + design por Cargo
design/
├── tokens.toml           # colores por tema, radios, espaciados, tipografía, duraciones
├── shortcuts.toml        # ActionId -> teclas
└── strings/es.toml       # textos de UI por clave (i18n)
fixtures/
├── projects/*.lexo       # proyectos de referencia (incluye ejemplos de core)
├── scenarios/*.json      # guiones: proyecto inicial + lista de acciones
└── golden/*.lexo         # salidas esperadas (generadas por core, revisadas en PR)
specs/parity-matrix.toml  # checklist de features con estado por frontend
src-tauri/                # se mantiene para Android (y exe Tauri mientras dure la transición)
```

### 3.1 `Action` como columna vertebral

Un único `enum Action` (con `ActionId` estable en `kebab-case`) define **qué puede hacer el usuario**:

```rust
pub enum Action {
    AddState { x: f64, y: f64 },
    AddTransition { from: StateId, to: StateId, symbol: Option<String> },
    MoveStates { ids: Vec<StateId>, dx: f64, dy: f64 },
    ToggleAccepting(StateId),
    MarkInitial(StateId),
    RenameState { id: StateId, label: String },
    InvertEdgeGroup { from: StateId, to: StateId },
    DeleteSelection,
    Undo, Redo,
    AutoLayout(LayoutStrategy),
    // ... simulación, archivo, vista
}
```

- La **Web** genera `Action` desde eventos DOM y la manda a WASM (`editor_apply(project_json, action_json)`).
- **egui** genera la misma `Action` desde `egui::Response` y llama a `editor.apply(action)`.
- Los **atajos** (`shortcuts.toml`) mapean teclas → `ActionId`; los **menús, tooltips y el diálogo de atajos** se generan desde `ActionId` + `strings/es.toml`. Si se agrega una acción, el compilador obliga a darle texto y (opcionalmente) atajo en ambos lados.

### 3.2 Arrastres a 60 FPS

Mandar el proyecto completo por WASM en cada `pointermove` es innecesario. Regla: durante un arrastre la UI mueve una **posición fantasma local**; al soltar emite **una** `Action::MoveStates`. Así el historial queda idéntico en ambas UIs y se respeta la transacción de arrastre actual.

### 3.3 Geometría compartida

`lexomata-editor::geometry` devuelve primitivas independientes del renderer (`EdgeGeometry { start, control, end, label_pos, arrow_tip, arrow_angle }`). React las vuelca a `<path d=…>`; egui a `epaint::QuadraticBezierShape`. Con eso **las aristas, bucles y etiquetas caen en las mismas coordenadas** por construcción. El exportador SVG usa esas mismas primitivas, así que el SVG exportado desde escritorio y web es byte a byte idéntico.

---

## 4. Formato de archivo y esquema versionado único

1. **Única autoridad:** los structs `serde` de `lexomata-core::model`. Se elimina `normalizeProject` de TS y se sustituye por `editor_load(json) -> { project, warnings }` (WASM).
2. **JSON Schema generado:** `schemars` produce `schema/lexo-v1.schema.json` en `cargo test`; el test falla si el archivo commiteado no coincide. Los tipos TS (`engine/types.ts`) se generan desde ese esquema (`json-schema-to-typescript`) o con `ts-rs`, en vez de escribirse a mano.
3. **Migraciones:** `schemaVersion` semántico. `normalize.rs` tiene una cadena `migrate_1_0_to_1_1(...)` etc. Lectura tolerante (campos desconocidos se conservan en `extra`), escritura siempre en la última versión. Un archivo creado en escritorio se abre en web y viceversa: fixtures cruzados lo prueban.
4. **Preferencias de UI** (tema, acento, densidad, posición del dock, ancho del inspector) también pasan a un struct Rust `UiPrefs` serializable, mismo JSON en `localStorage` y en `%APPDATA%\Lexomata\prefs.json`.

---

## 5. Design tokens, atajos y textos (`design/`)

Implementado el 2026-11-28 (fase 8.3).

- **Fuente única:**
  - `design/tokens.toml`: colores por tema (`dark`, `light`, `soft-light`), acentos (cobalto, esmeralda, ámbar, pizarra), tipografías, radios, tiempos y medidas de layout (barra superior 48, inspector 344 [280–520]).
  - `design/ui.toml`: herramientas del Dock, acciones de vista, pestañas del inspector, velocidades de simulación, grupos de la guía de atajos y ~100 textos compartidos.
- **`crates/lexomata-design/build.rs` genera tres salidas:**
  - Para la app nativa (Rust): `Palette`, `DARK`/`LIGHT`/`SOFT_LIGHT`, `ACCENTS`, radios, medidas, y `ui::{TOOLS, VIEW_ACTIONS, INSPECTOR_TABS, SIM_*, SHORTCUT_GROUPS, strings::*}`.
  - `apps/web/src/styles/tokens.css`, con la cabecera `GENERADO`.
  - `apps/web/src/generated/ui.ts`, del que leen `Dock.tsx`, `ShortcutsDialog.tsx`, `SimulationBar.tsx` (velocidades y límites) e `Inspector.tsx` (pestañas).
- **Regenerar:** `npm run design:gen` (`scripts/design-gen.mjs`, funciona igual en PowerShell).
  - El test `crates/lexomata-design/tests/web_in_sync.rs` falla si `tokens.css` o `ui.ts` no coinciden con los TOML.
  - Así, `cargo test --workspace` detecta CSS editado a mano o una regeneración olvidada.
- **Fuentes e iconos:** `scripts/build-native-fonts.py` toma los mismos archivos que usa la web:
  - Plus Jakarta Sans 400/600 y JetBrains Mono 500 + griego, de `@fontsource`, convertidos a TTF.
  - Un subconjunto de la fuente Lucide de la misma versión que `lucide-react`.
  - Los guarda en `apps/desktop/assets/fonts/` y genera `apps/desktop/src/icons.rs`.
  - Los iconos se piden por el mismo nombre que en `ui.toml` (`icons::by_name("mouse-pointer-2")`).
- **Disposición nativa = web** (`apps/desktop/src/{app,canvas,inspector,widgets}.rs` replican `TopBar`, `Dock`, `GraphCanvas`, `Inspector` y `SimulationBar`): mismos menús y orden, mismos colores de nodos y aristas (activa discontinua, brillo del estado activo), los mismos diálogos (nuevo proyecto, cambio AF/MT, atajos, personalizar) y los mismos avisos.
- **Regla común de pestañas del inspector:** si no cabe todo, solo la pestaña activa muestra el texto. En la web, el resto lo muestra a partir de `2xl`; en el escritorio, con un inspector de 400 px o más.
- **Pendiente:**
  - Unificar las paletas de exportación (`exporters.ts::PALETTES`) bajo `[export.*]`.
  - Migrar a `ui.ts` el resto de textos de la web; hoy están ahí, pero solo los usan los cuatro componentes citados.
- **Tolerancias permitidas:**
  - Sombras CSS frente a `egui::Shadow`, sin desenfoque de fondo.
  - JetBrains Mono no tiene negrita embebida.
  - Las flechas `→` salen de la fuente Hack de egui.

---

## 6. Tests de paridad

Tres niveles, del más barato al más caro:

| Nivel | Qué prueba | Web | Escritorio |
| :--- | :--- | :--- | :--- |
| **1. Golden de motor** | `fixtures/projects/*.lexo` → validación, definición formal, simulación, conversión, minimización, `.jff`, SVG, TikZ, layout | Vitest carga el fixture, llama a WASM y compara con `golden/*.json` | `cargo test` llama a Rust directo y compara con el mismo golden |
| **2. Guiones de acciones** | `scenarios/*.toml`: proyecto inicial + secuencia de `Action` (incl. Undo/Redo) → proyecto final esperado | Vitest despacha las acciones por el store de React (no por WASM directo) para cubrir el cableado | Test que despacha las mismas acciones por el `AppState` de egui |
| **3. UI de punta a punta** | Atajos de teclado, flujos clave (crear AFD, simular, exportar), accesibilidad básica | Playwright (ya existe `e2e/`) | `egui_kittest` (AccessKit) con los **mismos nombres de escenario** |

Ejemplo de guion (JSON para que Vitest lo lea sin dependencias; es el mismo JSON que `Action`):

```json
{
  "id": "create-dfa-ends-in-01",
  "features": ["edit.add-state", "edit.add-transition", "edit.toggle-accepting", "history.undo-redo"],
  "start": { "machineType": "DFA", "name": "Termina en 01" },
  "actions": [
    { "type": "addState", "x": 480, "y": 260 },
    { "type": "addTransition", "from": "s0", "to": "s1", "rule": { "kind": "FA", "symbol": "0" } },
    { "type": "toggleAccepting", "id": "s1" },
    { "type": "undo" }
  ],
  "expectSimulation": [{ "input": "101", "verdict": "ACCEPTED" }]
}
```

Los goldens se regeneran con `LEXOMATA_BLESS=1 cargo test -p lexomata-editor --test scenarios` y se revisan en el PR como cualquier código. **Comparar siempre JSON parseado, no texto:** serde escribe `260.0` y JavaScript `260`.

---

## 7. Matriz de features (`specs/parity-matrix.toml`)

Checklist legible por máquina; cada feature tiene un id estable que también aparece en los tests:

```toml
[[feature]]
id = "edit.invert-edge-group"
title = "Invertir reglas de una arista (Ctrl+clic / menú)"
web = "done"         # done | partial | missing | n/a
desktop = "missing"
tests = ["scenario:invert-edge", "e2e:edge-context-menu"]
tolerance = ""       # diferencias visuales aceptadas, si las hay
```

- `scripts/parity-report` falla CI si una feature `done` en un frontend no tiene al menos un test de nivel 2 o 3 en ese frontend, o si un id del test no existe en la matriz.
- Genera `PARITY.md` (tabla) para leer el estado de un vistazo.
- **Regla de PR (añadir a AGENTS.md):** toda feature nueva de UI declara su id en la matriz y marca ambos frontends; si solo se implementa en uno, queda `missing` en el otro de forma explícita y visible.
- **Criterio de release del exe nativo:** 100 % de features `required = true` en `done` para escritorio.

---

## 8. Plan por fases

| Fase | Entregable | Tamaño estimado |
| :--- | :--- | :--- |
| **8.0** | Esta spec + `parity-matrix.toml` inicial inventariando lo que hace hoy la web | Pequeño |
| **8.1** | `lexomata-editor`: port de `project.ts` (comandos), `geometry.ts`, `layout.ts`, `normalizeProject`, historial; goldens nivel 1 y 2; bindings WASM | Medio |
| **8.2** | La web usa `lexomata-editor` vía WASM y borra el TS duplicado; Vitest corre los mismos fixtures. Sin cambios visibles para el usuario | Medio |
| **8.3** | `lexomata-design` + generación de `tokens.css`, atajos y textos; CI con `git diff --exit-code` | Pequeño |
| **8.4** | Prototipo `apps/desktop` (egui): lienzo con zoom/pan, estados, aristas con la geometría compartida, inspector básico, simulación AFD paso a paso, abrir/guardar `.lexo`, tema oscuro/claro | Medio |
| **8.5** | Completar matriz en escritorio (MT con cinta animada, lotes, conversión/minimización, exportar SVG/PNG/TikZ, `.jff`, preferencias, ejemplos) + `egui_kittest` | Grande |
| **8.6** | Exportadores SVG/TikZ a Rust; release Windows nativo en `CompileLexomata.ps1` y `release-desktop.yml` | Pequeño |

El prototipo egui (8.4) puede empezar en paralelo con 8.1 usando solo `lexomata-core`, pero **no se escribe lógica de edición dentro de `apps/desktop`**: lo que falte se añade a `lexomata-editor`.

---

## 9. Decisiones (resueltas 2026-11-28)

Rob aprobó la opción 2 (migrar). Para el resto rigen las recomendaciones mientras no indique lo contrario.

### 9.1 Planteamiento original

1. **¿El exe nativo reemplaza al exe Tauri?** Recomendado: sí, cuando la matriz esté completa; hasta entonces se publican ambos. Tauri queda solo para Android.
2. **¿Migrar la lógica de edición TS a Rust (8.1–8.2)?** Recomendado: sí. Es la única forma de "consistencia total"; la alternativa (mantener TS y solo comparar con fixtures) detecta divergencias pero obliga a escribir todo dos veces.
3. **Idioma:** ¿solo español o preparar inglés? Recomendado: catálogo `strings/es.toml` desde ya; añadir `en.toml` después cuesta poco.
4. **Google Drive en escritorio nativo:** recomendado dejarlo para después de la paridad base (el OAuth loopback de `src-tauri/oauth_loopback.rs` se puede reutilizar).
5. **Tolerancia visual:** ¿paridad de comportamiento y geometría (recomendado) o también pixel a pixel? Pixel a pixel entre navegador y egui no es realista (antialiasing, sombras, fuentes); se propone igualdad de tokens + geometría + capturas revisadas a ojo.

---

## 10. Estado de implementación (2026-11-28)

### Hecho
- **`crates/lexomata-editor`** (nuevo, Rust puro):
  - `ops.rs`: port 1:1 de `model/project.ts` (crear, añadir estado/transición con símbolo libre, mover con rejilla, pegar subgrafo, borrar, invertir, reasignar, comentar aristas, inicial/aceptación, modo estricto, nombre de archivo). Redondeo idéntico a `Math.round`.
  - `actions.rs`: `enum Action` serializable (`{"type":"addState",...}`) con `Action::id()` estable en `kebab-case`.
  - `history.rs` + `editor.rs`: historial idéntico a `useProjectStore.ts` (límite 60, coalescencia 600 ms, transacciones de arrastre). `Editor` es la fachada que usan las dos UIs.
  - `geometry.rs`: port de `geometry.ts` (recorte en nodos, bidireccionales a 36, lazos cúbicos, `fitCamera`, `clampZoom`) + hit-testing, `zoom_at` y `curve_offset_from_drag` (antes en `GraphCanvas.tsx`).
  - `layout.rs`, `labels.rs`, `normalize.rs` (sustituye `normalizeProject`), `scene.rs` (aristas agrupadas listas para dibujar: geometría, etiqueta, tamaño de etiqueta, nota). La regla "curvar si hay arista inversa y ninguna tiene curvatura manual" estaba duplicada en `GraphCanvas.tsx` y `exporters.ts`; ahora vive solo en `labels::has_reverse`.
  - Tests: `tests/ops_parity.rs` (port de `project.test.ts` y `layout.test.ts`), `tests/history.rs`, `tests/scenarios.rs` (fixtures + goldens).
- **`crates/lexomata-wasm`**: `EditorSession` (clase con historial; única excepción documentada a "funciones sin estado", porque el historial debe vivir junto a las acciones), `editor_create_project`, `editor_normalize`, `editor_scene_edges`, `editor_fit_camera`.
- **`fixtures/`**: 3 escenarios con goldens (AFD termina en 01 con undo/redo y veredictos, edición de aristas, arrastre + pegar + layout en MT).
- **`apps/desktop`** (`lexomata-native`, binario `lexomata`): egui 0.37 con renderer **glow/OpenGL** (sin WebView2, sin DX12/Vulkan obligatorio). Lienzo con zoom anclado al cursor, pan, rejilla, arrastre de estados (una transacción = un deshacer), curvatura de aristas, herramientas V/S/T/X, menú contextual, inspector (estado, reglas FA/MT, proyecto, validación, definición formal), simulación AFD/AFN/MT paso a paso con reproductor, cinta MT, abrir/guardar `.lexo`/`.jff` con diálogo nativo, abrir archivo pasado por argumento, ejemplos, tema claro/oscuro y los atajos de `ShortcutsDialog.tsx`.
- Medición inicial (Linux, render por software Mesa, build release): binario 8,4 MB, ~116 MB de RSS. En Windows con driver GPU debería ser menor; medir allí antes de comparar con Tauri.

- **8.3 Interfaz común (2026-11-28):** `design/` + `crates/lexomata-design` (§5), fuentes e iconos Lucide embebidos, y la UI nativa rehecha con la disposición de la web.
  - Nuevas en el escritorio: pestañas Tabla δ y Lotes, Formal con Texto/LaTeX/copiar, AFN→AFD (con o sin sumidero), minimizar, reubicar arista, comentarios de arista, Ctrl+clic para invertir varias reglas, tema claro suave y acentos.
  - Atajos añadidos: Alt+1..4, ?, Ctrl+N y Ctrl+E.
  - `Editor::commit_project` (deshacer para transformaciones).
  - Capturas comparativas en `lexomata/comparacion/` (carpeta del proyecto).

### Pendiente (en orden)
1. **8.2 Web → editor compartido:** sustituir en `apps/web` `model/project.ts`, `useProjectStore.ts`, `geometry.ts`, `layout.ts` y `normalizeProject` por `EditorSession`/`editor_scene_edges`; Vitest debe correr `fixtures/scenarios/*.json` contra el store de React.
2. Mover el reproductor de simulación a `lexomata-editor::player` (hoy en `apps/desktop/src/simulation.rs` y `useFaSimulation.ts`/`useTuringSimulation.ts`); edición de celdas de la cinta en el escritorio.
3. Exportadores SVG/TikZ/PNG a Rust (el diálogo Exportar del escritorio ya existe y los marca como "Próximamente"); preferencias persistentes, posición del Dock/simulación, recientes, historial de versiones y autoguardado.
4. `egui_kittest` para escenarios de UI y capturas automáticas web↔nativo; `scripts/parity-report`; `release-desktop.yml`.
