/**
 * Executa a CLI do Tauri com o diretório de trabalho em `src-mobile-tauri`,
 * para que o projeto Android seja gerado/compilado no lugar certo
 * (o CLI descobre o projeto a partir do Cargo.toml/tauri.conf.json do cwd).
 *
 * Uso: node scripts/tauri-android.mjs <args do tauri android...>
 */
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ensureSigningEnvironment, patchGradleSigning } from './configure-android-signing.mjs';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const projectDir = path.join(root, 'src-mobile-tauri');
const cliJs = path.join(root, 'node_modules', '@tauri-apps', 'cli', 'tauri.js');
const cliArgs = process.argv.slice(2);

if (!existsSync(cliJs)) {
  console.error('CLI do Tauri não encontrada. Rode `pnpm install` antes.');
  process.exit(1);
}

if (cliArgs[0] === 'build') {
  const gradleFile = path.join(projectDir, 'gen', 'android', 'app', 'build.gradle.kts');
  if (!existsSync(gradleFile)) {
    console.error('Projeto Android não inicializado. Rode `pnpm tauri:android:init` antes.');
    process.exit(1);
  }
  ensureSigningEnvironment(process.env);
  patchGradleSigning();
}

const args = [cliJs, 'android', ...cliArgs];
const result = spawnSync(process.execPath, args, {
  cwd: projectDir,
  stdio: 'inherit',
  env: process.env,
});

if (result.error) {
  console.error(result.error);
  process.exit(1);
}
process.exit(result.status ?? 1);
