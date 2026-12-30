// Единственная точка связи с аудио. В Tauri ходит в Rust, в браузере (npm run dev) отдаёт демо-данные.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export const SPEC_BANDS = 128;
export const specFreq = (i) => 20 * 1000 ** ((i + 0.5) / SPEC_BANDS);
export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

let threshold = 0, bypass = false;
let latest = { spectrum: null, gr: 0 };
const t0 = performance.now();
const call = (cmd, args) => isTauri && invoke(cmd, args).catch((e) => console.error(cmd, e));

if (isTauri) listen('meters', (e) => (latest = e.payload));

export const backend = {
  setBands(bands) { call('set_bands', { bands }); },
  setLimiter(lim) { threshold = lim.threshold; call('set_limiter', { lim }); },
  setBypass(b) { bypass = b; call('set_bypass', { bypass: b }); },
  setOutput(id) { call('set_output', { id }); },
  setVolume(level) { call('set_volume', { level }); },
  setMute(muted) { call('set_mute', { muted }); },
  onVolume(cb) { return isTauri ? listen('volume', (e) => cb(e.payload)) : Promise.resolve(); },
  installCable() { call('install_cable'); },
  async shouldAskAutostart() { return isTauri ? invoke('should_ask_autostart').catch(() => false) : false; },
  setAutostart(enabled) { call('set_autostart', { enabled }); },
  openCableSite() { call('open_cable_site'); },
  onState(cb) { return isTauri ? listen('state', (e) => cb(e.payload)) : Promise.resolve(); },

  // Заполняет out[] уровнями полос в дБFS.
  spectrum(out) {
    if (isTauri) { latest.spectrum ? out.set(latest.spectrum) : out.fill(-100); return; }
    const t = (performance.now() - t0) / 1000;
    for (let i = 0; i < SPEC_BANDS; i++) {
      const f = specFreq(i);
      const wob = 7 * Math.sin(t * 2.1 + i * 0.37) * Math.sin(t * 0.7 + i * 0.11) + 3 * Math.sin(t * 5 + i);
      out[i] = -22 - 4.2 * Math.log2(f / 50) + wob + (f < 120 ? 10 * Math.max(0, Math.sin(t * 7)) : 0);
    }
  },

  // Текущая gain reduction в дБ (положительное число).
  gr() {
    if (isTauri) return latest.gr;
    if (bypass) return 0;
    const t = (performance.now() - t0) / 1000;
    return Math.max(0, -threshold) * (0.25 + 0.75 * Math.max(0, Math.sin(t * 7))) * 0.8;
  },
};
