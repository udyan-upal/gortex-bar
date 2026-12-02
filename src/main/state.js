'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { app } = require('electron');

/**
 * Holds the last good snapshot so the popover can paint instantly and keep
 * showing something sensible while the daemon is down.
 */

let current = null;
let loaded = false;

function file() {
  return path.join(app.getPath('userData'), 'snapshot.json');
}

function load() {
  if (loaded) return current;
  loaded = true;
  try {
    const parsed = JSON.parse(fs.readFileSync(file(), 'utf8'));
    if (parsed && typeof parsed === 'object' && parsed.fetchedAt) current = parsed;
  } catch {
    current = null;
  }
  return current;
}

function get() {
  return current || load();
}

function set(snapshot) {
  current = snapshot;
  try {
    fs.mkdirSync(path.dirname(file()), { recursive: true });
    const tmp = `${file()}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(snapshot));
    fs.renameSync(tmp, file());
  } catch {
    /* cache is best-effort */
  }
  return current;
}

module.exports = { get, set, load };
