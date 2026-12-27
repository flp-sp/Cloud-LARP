/**
 * Configura a assinatura do APK release no projeto Android gerado pelo Tauri.
 *
 * Usa o keystore indicado pelas variáveis:
 *   ANDROID_KEYSTORE_PATH, ANDROID_KEYSTORE_PASSWORD,
 *   ANDROID_KEY_ALIAS, ANDROID_KEY_ALIAS_PASSWORD
 * (por exemplo, preenchidas a partir dos GitHub Secrets no CI).
 *
 * Sem essas variáveis, gera/usa um keystore de debug em ~/.android para
 * permitir instalar o APK via sideload em builds de teste.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const gradleFile = path.join(root, 'src-mobile-tauri', 'gen', 'android', 'app', 'build.gradle.kts');

export function ensureSigningEnvironment(env = process.env) {
  if (!env.ANDROID_KEYSTORE_PATH) {
    const keystoreDir = path.join(os.homedir(), '.android');
    const keystorePath = path.join(keystoreDir, 'cloud-larp-debug.keystore');
    if (!existsSync(keystorePath)) {
      mkdirSync(keystoreDir, { recursive: true });
      execFileSync('keytool', [
        '-genkeypair',
        '-v',
        '-keystore', keystorePath,
        '-storepass', 'android',
        '-keypass', 'android',
        '-alias', 'androiddebugkey',
        '-keyalg', 'RSA',
        '-keysize', '2048',
        '-validity', '10000',
        '-dname', 'CN=Android Debug,O=Android,C=US',
      ], { stdio: 'ignore' });
    }
    env.ANDROID_KEYSTORE_PATH = keystorePath;
    env.ANDROID_KEYSTORE_PASSWORD ||= 'android';
    env.ANDROID_KEY_ALIAS ||= 'androiddebugkey';
    env.ANDROID_KEY_ALIAS_PASSWORD ||= 'android';
  }
  return env;
}

export function patchGradleSigning() {
  if (!existsSync(gradleFile)) return false;
  const original = readFileSync(gradleFile, 'utf8');
  if (original.includes('signingConfigs {')) return false;

  const envExpr = (name, fallback) =>
    `System.getenv("${name}") ?: ${fallback}`;

  const signingBlock = [
    '    signingConfigs {',
    '        create("release") {',
    `            storeFile = file(${envExpr('ANDROID_KEYSTORE_PATH', '(System.getProperty("user.home") + "/.android/cloud-larp-debug.keystore")')})`,
    `            storePassword = ${envExpr('ANDROID_KEYSTORE_PASSWORD', '"android"')}`,
    `            keyAlias = ${envExpr('ANDROID_KEY_ALIAS', '"androiddebugkey"')}`,
    `            keyPassword = ${envExpr('ANDROID_KEY_ALIAS_PASSWORD', '"android"')}`,
    '        }',
    '    }',
    '',
  ].join('\n');

  let patched = original.replace('    buildTypes {', `${signingBlock}    buildTypes {`);
  patched = patched.replace(
    /(getByName\("release"\) \{\n)/,
    '$1            signingConfig = signingConfigs.getByName("release")\n',
  );
  if (patched === original) return false;
  writeFileSync(gradleFile, patched);
  return true;
}
