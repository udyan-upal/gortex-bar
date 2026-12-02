#!/usr/bin/env node

/**
 * Copies the freshly built .app into /Applications so it survives terminal
 * sessions and can be used with "Start at login".
 *
 *   pnpm build && pnpm install:app
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const root = path.resolve(import.meta.dirname, '..');
const dist = path.join(root, 'dist');
const target = '/Applications/gortex-bar.app';

function fail(message) {
  console.error(`\n  ✗ ${message}\n`);
  process.exit(1);
}

if (!fs.existsSync(dist)) {
  fail('No dist/ folder. Run `pnpm build` first.');
}

// Electron's arch dir names; prefer the host arch, fall back to whatever exists.
const archDir = process.arch === 'arm64' ? 'mac-arm64' : 'mac';
const candidates = [
  path.join(dist, archDir, 'gortex-bar.app'),
  path.join(dist, 'mac-universal', 'gortex-bar.app'),
  path.join(dist, 'mac', 'gortex-bar.app'),
  path.join(dist, 'mac-arm64', 'gortex-bar.app'),
  path.join(dist, 'mac-x64', 'gortex-bar.app'),
];

const built = candidates.find((candidate) => fs.existsSync(candidate));
if (!built) {
  fail('Could not find gortex-bar.app in dist/. Run `pnpm build` again.');
}

// Quit a running copy first so the bundle is not replaced under it.
try {
  execFileSync('pkill', ['-f', `${target}/Contents/MacOS`], { stdio: 'ignore' });
} catch {
  /* nothing running */
}

if (fs.existsSync(target)) {
  fs.rmSync(target, { recursive: true, force: true });
}

try {
  // ditto preserves the bundle metadata (signature, extended attributes) that
  // cp -R can mangle.
  execFileSync('ditto', [built, target], { stdio: 'inherit' });
} catch (err) {
  if (err.code === 'EACCES' || String(err.message).includes('Permission denied')) {
    fail(`No permission to write ${target}. Try: sudo ditto "${built}" "${target}"`);
  }
  fail(`Copy failed: ${err.message}`);
}

console.log(`\n  ✓ Installed ${target}`);
console.log(`  Built for ${os.arch()} from ${path.relative(root, built)}\n`);

if (process.argv.includes('--open')) {
  execFileSync('open', [target], { stdio: 'inherit' });
  console.log('  Opened. Look for the gortex mark in the menu bar.\n');
}
