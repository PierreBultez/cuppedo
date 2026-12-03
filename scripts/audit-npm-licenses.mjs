#!/usr/bin/env node
/**
 * Cuppedo npm License Audit (AGENTS.md §3.8)
 *
 * Strictly separates runtime dependencies from dev/build dependencies using
 * package-lock.json (lockfile v3) and node_modules metadata:
 *   - Runtime allowlist:   MIT, Apache-2.0, BSD-*, ISC, 0BSD
 *   - Dev/build allowlist: Runtime + MPL-2.0, Python-2.0, CC-BY-4.0, BlueOak-1.0.0
 */

import fs from 'node:fs';
import path from 'node:path';

const ROOT = process.cwd();
const LOCKFILE_PATH = path.join(ROOT, 'package-lock.json');

const RUNTIME_ALLOWED = new Set([
  'MIT',
  'Apache-2.0',
  'ISC',
  '0BSD',
]);

const DEV_EXTRA_ALLOWED = new Set([
  'MPL-2.0',
  'Python-2.0',
  'CC-BY-4.0',
  'BlueOak-1.0.0',
]);

function isSingleLicenseAllowed(id, isDev) {
  const normalized = id.trim();
  if (RUNTIME_ALLOWED.has(normalized)) {
    return true;
  }
  if (/^BSD-\d-Clause(-[A-Za-z0-9.]+)?$/i.test(normalized) || normalized.toUpperCase() === 'BSD') {
    return true;
  }
  if (isDev && DEV_EXTRA_ALLOWED.has(normalized)) {
    return true;
  }
  return false;
}

/**
 * Evaluate simple SPDX expressions containing parentheses, OR, and AND.
 */
function evaluateSpdx(expr, isDev) {
  const s = expr.trim();
  if (!s) return false;

  // Strip balanced outer parentheses
  if (s.startsWith('(') && s.endsWith(')')) {
    let depth = 0;
    let wrapsWhole = true;
    for (let i = 0; i < s.length - 1; i++) {
      if (s[i] === '(') depth++;
      else if (s[i] === ')') depth--;
      if (depth === 0) {
        wrapsWhole = false;
        break;
      }
    }
    if (wrapsWhole) {
      return evaluateSpdx(s.slice(1, -1), isDev);
    }
  }

  // Split at top-level OR first (lower precedence)
  const orParts = splitTopLevel(s, ' OR ');
  if (orParts.length > 1) {
    return orParts.some((part) => evaluateSpdx(part, isDev));
  }

  // Split at top-level AND
  const andParts = splitTopLevel(s, ' AND ');
  if (andParts.length > 1) {
    return andParts.every((part) => evaluateSpdx(part, isDev));
  }

  return isSingleLicenseAllowed(s, isDev);
}

function splitTopLevel(expr, delimiter) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < expr.length; i++) {
    const ch = expr[i];
    if (ch === '(') depth++;
    else if (ch === ')') depth--;
    else if (depth === 0 && expr.slice(i, i + delimiter.length) === delimiter) {
      parts.push(expr.slice(start, i));
      i += delimiter.length - 1;
      start = i + 1;
    }
  }
  parts.push(expr.slice(start));
  return parts;
}

function resolveLicense(pkgPath, entry) {
  if (typeof entry.license === 'string' && entry.license.trim()) {
    return entry.license.trim();
  }
  const pkgJsonPath = path.join(ROOT, pkgPath, 'package.json');
  if (fs.existsSync(pkgJsonPath)) {
    const pkgJson = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    if (typeof pkgJson.license === 'string' && pkgJson.license.trim()) {
      return pkgJson.license.trim();
    }
    if (pkgJson.license && typeof pkgJson.license.type === 'string') {
      return pkgJson.license.type.trim();
    }
    if (Array.isArray(pkgJson.licenses) && pkgJson.licenses.length > 0) {
      return pkgJson.licenses
        .map((l) => (typeof l === 'string' ? l : l.type))
        .filter(Boolean)
        .join(' OR ');
    }
  }
  return null;
}

if (!fs.existsSync(LOCKFILE_PATH)) {
  console.error(`ERROR: ${LOCKFILE_PATH} not found. Run \`npm install\` first.`);
  process.exit(1);
}

const lockfile = JSON.parse(fs.readFileSync(LOCKFILE_PATH, 'utf8'));
const packages = lockfile.packages ?? {};

let runtimeCount = 0;
let devCount = 0;
const violations = [];
const licenseCounts = new Map();

for (const [pkgPath, entry] of Object.entries(packages)) {
  // Skip root workspace entry and local workspace packages
  if (pkgPath === '' || !pkgPath.includes('node_modules/') || entry.link === true) {
    continue;
  }

  const isDev = entry.dev === true || entry.devOptional === true;
  if (isDev) devCount++;
  else runtimeCount++;

  const license = resolveLicense(pkgPath, entry);
  const key = `${isDev ? 'dev' : 'runtime'}:${license ?? 'UNKNOWN'}`;
  licenseCounts.set(key, (licenseCounts.get(key) ?? 0) + 1);

  if (!license || !evaluateSpdx(license, isDev)) {
    violations.push({
      package: pkgPath,
      version: entry.version ?? 'unknown',
      scope: isDev ? 'dev/build' : 'runtime',
      license: license ?? 'MISSING',
    });
  }
}

console.log(
  `npm license audit scanned ${runtimeCount} runtime and ${devCount} dev/build packages.`,
);
for (const [k, count] of [...licenseCounts.entries()].sort()) {
  console.log(`  ${k}: ${count}`);
}

if (violations.length > 0) {
  console.error('\nDisallowed npm licenses detected:');
  for (const v of violations) {
    console.error(`  - [${v.scope}] ${v.package}@${v.version}: ${v.license}`);
  }
  process.exit(1);
}

console.log('OK: All npm runtime and dev/build licenses comply with AGENTS.md.');
