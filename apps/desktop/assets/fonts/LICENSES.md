# Licencias de las fuentes embebidas

Generadas por `scripts/build-native-fonts.py` a partir de los mismos paquetes que usa la web.

| Archivo | Origen | Licencia |
| :--- | :--- | :--- |
| `PlusJakartaSans-*.ttf` | `@fontsource/plus-jakarta-sans` (Tokotype) | SIL Open Font License 1.1 |
| `JetBrainsMono-*.ttf` | `@fontsource/jetbrains-mono` (JetBrains) | SIL Open Font License 1.1 |
| `lucide-subset.ttf` | `lucide-static` (misma versión que `lucide-react`) | ISC |

Solo se convierte el formato (woff2 → ttf) y se recorta Lucide a los iconos que usa la interfaz; no se modifican los glifos.
