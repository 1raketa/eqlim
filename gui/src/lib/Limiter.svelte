<script>
  import { onMount } from 'svelte';
  import { backend } from './backend.js';

  let { lim = $bindable() } = $props();
  let gr = $state(0), track, dragging = false;
  const TMIN = 30, GRMAX = 18, ticks = [0, 3, 6, 9, 12, 15, 18];
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

  onMount(() => {
    let raf, hold = 0;
    const f = () => { const v = backend.gr(); hold = v > hold ? v : hold + (v - hold) * 0.08; gr = hold; raf = requestAnimationFrame(f); };
    f(); return () => cancelAnimationFrame(raf);
  });

  function set(e) { const r = track.getBoundingClientRect(); lim.threshold = -Math.round(clamp((e.clientY - r.top) / r.height, 0, 1) * TMIN * 10) / 10; }
  function down(e) { dragging = true; track.setPointerCapture(e.pointerId); set(e); }
  const move = (e) => dragging && set(e);
  const up = () => (dragging = false);
</script>

<div class="panel">
  <div class="cols">
    <div class="col">
      <span class="cap">Threshold</span>
      <div class="fader" bind:this={track} onpointerdown={down} onpointermove={move} onpointerup={up} ondblclick={() => (lim.threshold = -6)}>
        <div class="rail"></div>
        <div class="knob" style="top:{(-lim.threshold / TMIN) * 100}%"></div>
      </div>
      <b class="val">{lim.threshold.toFixed(1)}</b>
    </div>
    <div class="col">
      <span class="cap">Gain reduction</span>
      <div class="meterwrap">
        <div class="meter"><div class="fill" style="height:{(clamp(gr, 0, GRMAX) / GRMAX) * 100}%"></div></div>
        <div class="scale">{#each ticks as t}<span style="top:{(t / GRMAX) * 100}%">{t ? '−' + t : 0}</span>{/each}</div>
      </div>
      <b class="val acc">−{gr.toFixed(1)}</b>
    </div>
  </div>

  <div class="row"><span>Ceiling</span><b>{lim.ceiling.toFixed(1)} dB</b></div>
  <input type="range" min="-12" max="0" step="0.1" bind:value={lim.ceiling} />
  <div class="row"><span>Release</span>
    <button class="auto" class:on={lim.auto} onclick={() => (lim.auto = !lim.auto)}>Auto</button>
    <b>{lim.auto ? '—' : Math.round(lim.release) + ' ms'}</b></div>
  <input type="range" min="10" max="1000" step="1" bind:value={lim.release} disabled={lim.auto} />
</div>

<style>
  .panel { height: 100%; padding: 16px 18px; display: flex; flex-direction: column; gap: 6px; }
  .cols { flex: 1; min-height: 0; display: flex; gap: 14px; margin-bottom: 8px; }
  .col { flex: 1; display: flex; flex-direction: column; align-items: center; gap: 8px; min-height: 0; }
  .cap { font-size: 10.5px; color: var(--muted); text-transform: uppercase; letter-spacing: .6px; white-space: nowrap; }
  .val { font-variant-numeric: tabular-nums; font-size: 15px; } .acc { color: var(--accent); }
  .fader { position: relative; flex: 1; width: 44px; touch-action: none; cursor: ns-resize; }
  .rail { position: absolute; left: 50%; top: 0; bottom: 0; width: 6px; margin-left: -3px; border-radius: 3px; background: var(--track); }
  .knob { position: absolute; left: 50%; width: 38px; height: 22px; margin: -11px 0 0 -19px; border-radius: 8px; background: var(--surface); border: 1px solid var(--line); box-shadow: 0 2px 8px rgba(20,18,40,.18); }
  .knob::after { content: ''; position: absolute; left: 8px; right: 8px; top: 10px; height: 2px; border-radius: 1px; background: var(--accent); }
  .meterwrap { position: relative; flex: 1; width: 62px; display: flex; gap: 6px; }
  .meter { width: 26px; height: 100%; border-radius: 8px; background: var(--track); overflow: hidden; box-shadow: inset 0 1px 3px rgba(20,18,40,.12); }
  .fill { width: 100%; background: linear-gradient(var(--accent2), var(--accent)); border-radius: 0 0 8px 8px; }
  .scale { position: relative; flex: 1; font-size: 10px; color: var(--muted); } .scale span { position: absolute; transform: translateY(-50%); }
  .scale span:first-child { transform: none; } .scale span:last-child { transform: translateY(-100%); }
  .row { display: flex; align-items: center; gap: 8px; color: var(--muted); margin-top: 4px; } .row span { flex: 1; } .row b { color: var(--text); font-variant-numeric: tabular-nums; }
  .auto { border: 1px solid var(--line); background: var(--surface); border-radius: 999px; padding: 1px 9px; font-size: 11px; color: var(--muted); }
  .auto.on { background: var(--accent); border-color: var(--accent); color: var(--on-accent, #fff); }
  input[type=range] { width: 100%; accent-color: var(--accent); margin: 0 0 6px; } input:disabled { opacity: .35; }
</style>
