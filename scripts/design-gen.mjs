// Regenera apps/web/src/styles/tokens.css y apps/web/src/generated/ui.ts
// desde design/*.toml (misma fuente que usa la app nativa). Funciona igual en
// Windows/PowerShell y en Linux/macOS porque no depende de la sintaxis del shell.
import { spawnSync } from 'node:child_process';

const result = spawnSync('cargo', ['test', '-p', 'lexomata-design', '--quiet'], {
  stdio: 'inherit',
  env: { ...process.env, LEXOMATA_BLESS: '1' },
  shell: process.platform === 'win32',
});
process.exit(result.status ?? 1);
