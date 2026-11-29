# Fixtures de paridad

Datos compartidos por **todas** las interfaces (web y escritorio). Ver `specs/11-NATIVE-DESKTOP-AND-PARITY.md` §6.

- `scenarios/*.json`: proyecto inicial + lista de `Action` (mismo JSON que `lexomata_editor::Action`).
- `golden/*.lexo`: proyecto esperado tras aplicar el guion.

Regenerar los goldens tras un cambio intencional (y revisar el diff en el PR):

```powershell
$env:LEXOMATA_BLESS=1; cargo test -p lexomata-editor --test scenarios; Remove-Item Env:LEXOMATA_BLESS
```

Todas las marcas de tiempo usan `2026-01-01T00:00:00Z` y el id `project-fixture` para que el resultado sea determinista.
