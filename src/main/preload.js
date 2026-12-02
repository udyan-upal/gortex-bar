'use strict';

const { contextBridge, ipcRenderer } = require('electron');

function subscribe(channel, callback) {
  const listener = (_event, payload) => callback(payload);
  ipcRenderer.on(channel, listener);
  return () => ipcRenderer.removeListener(channel, listener);
}

contextBridge.exposeInMainWorld('gortex', {
  bootstrap: () => ipcRenderer.invoke('gx:bootstrap'),
  refresh: () => ipcRenderer.invoke('gx:refresh'),
  sync: () => ipcRenderer.invoke('gx:sync'),
  daemon: (action) => ipcRenderer.invoke('gx:daemon', action),
  repo: (action, path) => ipcRenderer.invoke('gx:repo', { action, path }),
  reveal: (path) => ipcRenderer.invoke('gx:reveal', path),
  getSettings: () => ipcRenderer.invoke('gx:settings:get'),
  setSettings: (patch) => ipcRenderer.invoke('gx:settings:set', patch),
  setDaemonLoginItem: (enabled) => ipcRenderer.invoke('gx:daemon-login-item', enabled),
  openDocs: () => ipcRenderer.invoke('gx:open-docs'),
  openDashboard: () => ipcRenderer.invoke('gx:open-dashboard'),
  stopDashboard: () => ipcRenderer.invoke('gx:stop-dashboard'),
  binaryPath: () => ipcRenderer.invoke('gx:bin-path'),
  serviceStatus: () => ipcRenderer.invoke('gx:service-status'),
  quit: () => ipcRenderer.send('gx:quit'),
  onEvent: (callback) => subscribe('gx:event', callback),
});
