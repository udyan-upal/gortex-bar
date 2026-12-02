#!/usr/bin/env node

/**
 * Builds the `web/` git submodule (gortexhq/web) into a static export at
 * `build/web/` without modifying any tracked files inside the submodule.
 *
 * The built bundle uses a sentinel origin (`http://__GORTEX_ORIGIN__`) for
 * NEXT_PUBLIC_GORTEX_URL, which gortex-bar's built-in HTTP server rewrites to
 * its live local origin at runtime so `/v1/*` requests stay same-origin.
 *
 *   pnpm build:web
 */

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';

const root = path.resolve(import.meta.dirname, '..');
const webDir = path.join(root, 'web');
const stageDir = path.join(root, '.web-build');
const outDir = path.join(root, 'build', 'web');

const ORIGIN_SENTINEL = 'http://__GORTEX_ORIGIN__';

function fail(message) {
  console.error(`\n  ✗ ${message}\n`);
  process.exit(1);
}

if (!fs.existsSync(path.join(webDir, 'package.json'))) {
  fail(
    'The web/ submodule is missing or empty. Run:\n\n    git submodule update --init --recursive',
  );
}

const npmBin = process.platform === 'win32' ? 'npm.cmd' : 'npm';

// Install web dependencies if not already installed.
if (!fs.existsSync(path.join(webDir, 'node_modules', 'next'))) {
  console.log('\n  Installing web/ dependencies…\n');
  const installCmd = fs.existsSync(path.join(webDir, 'package-lock.json')) ? 'ci' : 'install';
  execFileSync(npmBin, [installCmd], { cwd: webDir, stdio: 'inherit' });
}

// Stage a clean build directory outside `web/` so the submodule stays untouched.
fs.rmSync(stageDir, { recursive: true, force: true });
fs.mkdirSync(stageDir, { recursive: true });

try {
  const copyEntries = [
    'src',
    'public',
    'package.json',
    'tsconfig.json',
    'postcss.config.mjs',
    'components.json',
  ];

  for (const entry of copyEntries) {
    const src = path.join(webDir, entry);
    if (!fs.existsSync(src)) continue;
    fs.cpSync(src, path.join(stageDir, entry), { recursive: true });
  }

  fs.symlinkSync(
    path.join(webDir, 'node_modules'),
    path.join(stageDir, 'node_modules'),
    'dir',
  );

  fs.writeFileSync(
    path.join(stageDir, 'next.config.mjs'),
    [
      '/** @type {import("next").NextConfig} */',
      'const nextConfig = {',
      '  output: "export",',
      '  images: { unoptimized: true },',
      '  trailingSlash: true,',
      // node_modules is a symlink into web/, outside the staged project dir;
      // widen Turbopack's root so the symlink stays inside it.
      `  turbopack: { root: ${JSON.stringify(root)} },`,
      '};',
      '',
      'export default nextConfig;',
      '',
    ].join('\n'),
  );

  const nextBin = path.join(webDir, 'node_modules', '.bin', 'next');
  console.log('\n  Building static dashboard from web/…\n');
  execFileSync(nextBin, ['build'], {
    cwd: stageDir,
    stdio: 'inherit',
    env: {
      ...process.env,
      NEXT_PUBLIC_GORTEX_URL: ORIGIN_SENTINEL,
      NEXT_TELEMETRY_DISABLED: '1',
    },
  });

  const exported = path.join(stageDir, 'out');
  if (!fs.existsSync(path.join(exported, 'index.html'))) {
    fail('Next.js build did not produce out/index.html.');
  }

  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(outDir), { recursive: true });
  fs.cpSync(exported, outDir, { recursive: true });

  console.log(`\n  ✓ Built web dashboard to ${path.relative(root, outDir)}\n`);
} finally {
  fs.rmSync(stageDir, { recursive: true, force: true });
}
