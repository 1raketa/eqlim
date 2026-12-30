<script>
  import { onMount } from 'svelte';
  import { F_MIN, F_MAX, bandCoeffs, totalDb } from './dsp.js';
  import { backend, SPEC_BANDS, specFreq } from './backend.js';

  let { bands = $bindable() } = $props();
  let menu = $state(null); // меню по правому клику: { i, x, y }
  let cv, ctx, w = 0, h = 0, hover = -1, drag = -1, col = {};
  const MAX_BANDS = 20; // как в dsp/src/eq.rs
  const TYPES = [['peak', 'Peak'], ['lowshelf', 'Low shelf'], ['highshelf', 'High shelf']];
  const RANGE = 15, L = 40, R = 14, T = 14, B = 26;
  const spec = new Float32Array(SPEC_BANDS);
  const span = Math.log10(F_MAX / F_MIN);
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  const fx = (f) => L + (Math.log10(f / F_MIN) / span) * (w - L - R);
  const xf = (x) => F_MIN * 10 ** (((x - L) / (w - L - R)) * span);
  const dy = (d) => T + (1 - (d + RANGE) / (2 * RANGE)) * (h - T - B);
  const yd = (y) => (1 - (y - T) / (h - T - B)) * 2 * RANGE - RANGE;
  const fmtF = (f) => (f >= 1000 ? +(f / 1000).toFixed(f >= 10000 ? 0 : 1) + 'k' : Math.round(f));

  function resize() {
    const r = cv.getBoundingClientRect(), dpr = devicePixelRatio || 1;
    w = r.width; h = r.height; cv.width = w * dpr; cv.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const s = getComputedStyle(cv), v = (n) => s.getPropertyValue(n).trim();
    col = { accent: v('--accent'), soft: v('--accent-soft'), line: v('--line'), muted: v('--muted'), zero: v('--zero'), surface: v('--surface'), text: v('--text') };
  }

  function draw() {
    ctx.clearRect(0, 0, w, h);
    ctx.font = '11px Inter, system-ui, sans-serif';
    ctx.lineWidth = 1;
    // сетка
    ctx.fillStyle = col.muted; ctx.textAlign = 'center';
    for (const f of [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000]) {
      ctx.strokeStyle = col.line; ctx.beginPath(); ctx.moveTo(fx(f) + .5, T); ctx.lineTo(fx(f) + .5, h - B); ctx.stroke();
      ctx.fillText(fmtF(f), fx(f), h - 8);
    }
    ctx.textAlign = 'right';
    for (const d of [-12, -6, 0, 6, 12]) {
      ctx.strokeStyle = d === 0 ? col.zero : col.line;
      ctx.beginPath(); ctx.moveTo(L, dy(d) + .5); ctx.lineTo(w - R, dy(d) + .5); ctx.stroke();
      ctx.fillText((d > 0 ? '+' : '') + d, L - 8, dy(d) + 4);
    }
    // спектр
    backend.spectrum(spec);
    const ph = h - T - B, sy = (db) => h - B - clamp((db + 90) / 80, 0, 1) * ph * 0.9;
    const g = ctx.createLinearGradient(0, T, 0, h - B);
    g.addColorStop(0, col.accent + '4d'); g.addColorStop(1, col.accent + '0a');
    ctx.beginPath(); ctx.moveTo(fx(specFreq(0)), h - B);
    for (let i = 0; i < SPEC_BANDS; i++) ctx.lineTo(fx(specFreq(i)), sy(spec[i]));
    ctx.lineTo(fx(specFreq(SPEC_BANDS - 1)), h - B); ctx.closePath(); ctx.fillStyle = g; ctx.fill();
    // кривая EQ
    const cs = bandCoeffs(bands), y0 = dy(0);
    ctx.beginPath();
    for (let x = L; x <= w - R; x += 2) { const y = dy(clamp(totalDb(cs, xf(x)), -RANGE, RANGE)); x === L ? ctx.moveTo(x, y) : ctx.lineTo(x, y); }
    ctx.strokeStyle = col.accent; ctx.lineWidth = 2.5; ctx.lineJoin = 'round'; ctx.stroke();
    ctx.lineTo(w - R, y0); ctx.lineTo(L, y0); ctx.closePath(); ctx.fillStyle = col.soft; ctx.fill();
    // узлы
    bands.forEach((b, i) => {
      if (!b.on) return;
      const x = fx(b.freq), y = dy(b.gain), act = i === hover || i === drag;
      // peak - кружок, shelf - квадрат со ступенькой в сторону действия
      const shelf = b.type !== 'peak', s = act ? 10 : 8;
      ctx.beginPath();
      shelf ? ctx.roundRect(x - s, y - s, 2 * s, 2 * s, 4) : ctx.arc(x, y, act ? 8 : 6, 0, 7);
      ctx.fillStyle = act ? col.accent : col.surface; ctx.fill();
      ctx.lineWidth = 2; ctx.strokeStyle = col.accent; ctx.stroke();
      if (shelf) {
        const up = b.type === 'lowshelf' ? -3 : 3;
        ctx.beginPath(); ctx.moveTo(x - 5, y + up); ctx.lineTo(x - 2, y + up); ctx.lineTo(x + 2, y - up); ctx.lineTo(x + 5, y - up);
        ctx.strokeStyle = act ? col.surface : col.accent; ctx.lineWidth = 1.6; ctx.stroke();
      }
    });
    if (hover >= 0 || drag >= 0) {
      const b = bands[drag >= 0 ? drag : hover], x = fx(b.freq), y = dy(b.gain);
      const t = `${fmtF(b.freq)} Hz  ${b.gain >= 0 ? '+' : ''}${b.gain.toFixed(1)} dB  Q ${b.q.toFixed(2)}`;
      const tw = ctx.measureText(t).width + 16, tx = clamp(x - tw / 2, L, w - R - tw), ty = y < 50 ? y + 16 : y - 40;
      ctx.fillStyle = col.text; ctx.beginPath(); ctx.roundRect(tx, ty, tw, 24, 8); ctx.fill();
      ctx.fillStyle = col.surface; ctx.textAlign = 'center'; ctx.fillText(t, tx + tw / 2, ty + 16);
    }
  }

  const pos = (e) => { const r = cv.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  const nodeAt = (x, y) => bands.findIndex((b) => b.on && Math.hypot(fx(b.freq) - x, dy(b.gain) - y) < 13);

  function down(e) { if (e.button !== 0) return; const i = nodeAt(...pos(e)); if (i >= 0) { drag = i; cv.setPointerCapture(e.pointerId); } }
  function move(e) {
    const [x, y] = pos(e);
    if (drag >= 0) { bands[drag].freq = clamp(xf(x), F_MIN, F_MAX); bands[drag].gain = Math.round(clamp(yd(y), -RANGE, RANGE) * 10) / 10; }
    else { hover = nodeAt(x, y); cv.style.cursor = hover >= 0 ? 'grab' : 'default'; }
  }
  const up = () => (drag = -1);
  function wheel(e) { const i = drag >= 0 ? drag : nodeAt(...pos(e)); if (i < 0) return; e.preventDefault(); bands[i].q = clamp(bands[i].q * Math.exp(-e.deltaY * 0.0015), 0.3, 10); }
  function dbl(e) { const i = nodeAt(...pos(e)); if (i >= 0) bands[i].gain = 0; }

  function context(e) {
    e.preventDefault();
    const [x, y] = pos(e), i = nodeAt(x, y);
    // i < 0: клик по пустому месту, предлагаем добавить полосу в этой точке
    const freq = clamp(xf(x), F_MIN, F_MAX), gain = Math.round(clamp(yd(y), -RANGE, RANGE) * 10) / 10;
    menu = { i, freq, gain, x: clamp(x, 0, w - 130), y: clamp(y, 0, h - (i >= 0 ? 170 : 40)) };
  }
  function resetBand() { bands[menu.i].gain = 0; menu = null; }
  function deleteBand() { bands.splice(menu.i, 1); hover = drag = -1; menu = null; }
  function addBand() {
    if (bands.length < MAX_BANDS) bands.push({ type: 'peak', freq: menu.freq, gain: menu.gain, q: 1, on: true });
    menu = null;
  }
  function setType(type) {
    const b = bands[menu.i];
    if (b.type !== type) { b.type = type; b.q = type === 'peak' ? 1 : 0.707; }
    menu = null;
  }
  const dismiss = (e) => { if (!e.target.closest?.('.menu')) menu = null; };

  onMount(() => {
    ctx = cv.getContext('2d'); resize();
    const ro = new ResizeObserver(resize); ro.observe(cv);
    // При смене темы перечитываем цвета.
    const mo = new MutationObserver(resize); mo.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    let raf; const frame = () => { draw(); raf = requestAnimationFrame(frame); }; frame();
    return () => { cancelAnimationFrame(raf); ro.disconnect(); mo.disconnect(); };
  });
</script>

<svelte:window onpointerdown={dismiss} onkeydown={(e) => e.key === 'Escape' && (menu = null)} onblur={() => (menu = null)} />

<div class="wrap">
<canvas bind:this={cv} oncontextmenu={context} onpointerdown={down} onpointermove={move} onpointerup={up} onwheel={wheel} ondblclick={dbl} onpointerleave={() => drag < 0 && (hover = -1)}></canvas>
  {#if menu}
    <div class="menu" style="left:{menu.x}px; top:{menu.y}px">
      {#if menu.i >= 0}
        {#each TYPES as [type, name] (type)}
          <button class:sel={bands[menu.i].type === type} onclick={() => setType(type)}>{name}</button>
        {/each}
        <hr />
        <button onclick={resetBand}>Reset band</button>
        <button onclick={deleteBand}>Delete band</button>
      {:else}
        <button disabled={bands.length >= MAX_BANDS} onclick={addBand}>{bands.length >= MAX_BANDS ? `${MAX_BANDS} bands max` : 'Add band'}</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap { position: relative; width: 100%; height: 100%; }
  .menu { position: absolute; z-index: 2; display: flex; flex-direction: column; min-width: 120px; padding: 4px; border: 1px solid var(--line); background: var(--surface); border-radius: 10px; box-shadow: 0 4px 16px rgba(0,0,0,.2); }
  .menu button { border: 0; background: none; color: var(--text); text-align: left; padding: 5px 12px; border-radius: 6px; white-space: nowrap; }
  .menu button:hover:enabled { background: var(--accent-soft); }
  .menu button.sel { color: var(--accent); font-weight: 600; }
  .menu button:disabled { color: var(--muted); }
  .menu hr { width: 100%; border: 0; border-top: 1px solid var(--line); margin: 3px 0; }
  canvas { width: 100%; height: 100%; display: block; touch-action: none; }</style>
