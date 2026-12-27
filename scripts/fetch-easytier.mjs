/**
 * Baixa os binários oficiais do EasyTier (core + cli) para a plataforma atual
 * e os posiciona como sidecars do Tauri em src-tauri/binaries/.
 *
 * Uso: pnpm easytier:fetch [versão]  (padrão: latest)
 */
import { createHash } from 'node:crypto';
import { existsSync } from 'node:fs';
import { mkdir, readFile } from 'node:fs/promises';
import path from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT = path.join(ROOT, 'src-tauri', 'binaries');

const PLATFORMS = {
  'linux-x64': { asset: 'easytier-linux-x86_64', triple: 'x86_64-unknown-linux-gnu', ext: '' },
  'linux-arm64': { asset: 'easytier-linux-aarch64', triple: 'aarch64-unknown-linux-gnu', ext: '' },
  'win32-x64': { asset: 'easytier-windows-x86_64', triple: 'x86_64-pc-windows-msvc', ext: '.exe' },
  'win32-arm64': { asset: 'easytier-windows-arm64', triple: 'aarch64-pc-windows-msvc', ext: '.exe' },
  'darwin-x64': { asset: 'easytier-macos-x86_64', triple: 'x86_64-apple-darwin', ext: '' },
  'darwin-arm64': { asset: 'easytier-macos-aarch64', triple: 'aarch64-apple-darwin', ext: '' },
};

const key = `${process.platform}-${process.arch}`;
const platform = PLATFORMS[key];
if (!platform) {
  console.error(`Plataforma não suportada: ${key}`);
  process.exit(1);
}

const versionArg = process.argv[2] || 'latest';
const api = versionArg === 'latest'
  ? 'https://api.github.com/repos/EasyTier/EasyTier/releases/latest'
  : `https://api.github.com/repos/EasyTier/EasyTier/releases/tags/${versionArg}`;

const res = await fetch(api, { headers: { 'User-Agent': 'cloud-larp' } });
if (!res.ok) throw new Error(`Falha ao consultar releases: HTTP ${res.status}`);
const release = await res.json();
const version = release.tag_name.replace(/^v/, '');
const zipName = `${platform.asset}-v${version}.zip`;
const zipAsset = release.assets.find((a) => a.name === zipName);
if (!zipAsset) throw new Error(`Asset não encontrado: ${zipName}`);

await mkdir(OUT, { recursive: true });
const zipPath = path.join(OUT, zipName);

if (!existsSync(zipPath)) {
  console.log(`Baixando ${zipName} (${(zipAsset.size / 1024 / 1024).toFixed(1)} MB)...`);
  const download = await fetch(zipAsset.browser_download_url);
  if (!download.ok || !download.body) throw new Error(`Falha no download: HTTP ${download.status}`);
  await pipeline(download.body, (await import('node:fs')).createWriteStream(zipPath));
}

// Verifica checksum se disponível
const sumsAsset = release.assets.find((a) => a.name === 'SHA256SUMS');
if (sumsAsset) {
  const sums = await (await fetch(sumsAsset.browser_download_url)).text();
  const expected = sums.split('\n').find((l) => l.trim().endsWith(zipName))?.split(/\s+/)[0];
  if (expected) {
    const actual = createHash('sha256').update(await readFile(zipPath)).digest('hex');
    if (actual !== expected) throw new Error(`SHA256 inválido para ${zipName}`);
    console.log('SHA256 conferido.');
  }
}

// Extrai com unzip (disponível no Linux/macOS/Windows Git Bash) ou PowerShell
const { execFileSync } = await import('node:child_process');
const tmp = path.join(OUT, `_extract_${version}`);
const { rm } = await import('node:fs/promises');
await rm(tmp, { recursive: true, force: true });
await mkdir(tmp, { recursive: true });
if (process.platform === 'win32') {
  // Evita Expand-Archive (quebra em alguns runners Windows por causa do overload
  // de ExtractToDirectory) usando o overload de 2 argumentos do .NET.
  const psQuote = (value) => `'${value.replace(/'/g, "''")}'`;
  execFileSync('powershell', [
    '-NoProfile', '-Command',
    `Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::ExtractToDirectory(${psQuote(zipPath)}, ${psQuote(tmp)})`,
  ], { stdio: 'inherit' });
} else {
  execFileSync('unzip', ['-oq', zipPath, '-d', tmp], { stdio: 'inherit' });
}

// Localiza recursivamente easytier-core e easytier-cli
async function findBin(dir, name) {
  for (const entry of await (await import('node:fs/promises')).readdir(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      const found = await findBin(full, name);
      if (found) return found;
    } else if (entry.name.toLowerCase() === `${name}${platform.ext}`.toLowerCase()) {
      return full;
    }
  }
  return null;
}

for (const name of ['easytier-core', 'easytier-cli']) {
  const src = await findBin(tmp, name);
  if (!src) throw new Error(`Binário ${name} não encontrado no ZIP`);
  const dest = path.join(OUT, `${name}-${platform.triple}${platform.ext}`);
  await (await import('node:fs/promises')).copyFile(src, dest);
  if (process.platform !== 'win32') {
    await (await import('node:fs/promises')).chmod(dest, 0o755);
  }
  console.log(`Instalado: ${dest}`);
}

await (await import('node:fs/promises')).rm(tmp, { recursive: true, force: true });
console.log(`EasyTier v${version} pronto.`);
