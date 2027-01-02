<script>
  import { onMount } from 'svelte';
  import EqCurve from './lib/EqCurve.svelte';
  import Limiter from './lib/Limiter.svelte';
  import { defaultBands } from './lib/dsp.js';
  import { backend } from './lib/backend.js';

  // Настройки переживают перезапуск приложения. Threshold 0 по умолчанию, чтобы звук не прыгал по громкости.
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem('eqlim')) ?? {}; } catch {}

  let bands = $state(saved.bands ?? defaultBands());
  let lim = $state(saved.lim ?? { threshold: 0, ceiling: -0.3, release: 100, auto: true });
  let bypass = $state(saved.bypass ?? false);
  const themes = [
    ['light', 'Light', '#6d4aff', '#f4f3f1'], ['dark', 'Dark', '#8d72ff', '#131217'],
    ['ocean', 'Ocean', '#22b8e0', '#0b1520'], ['neon', 'Neon', '#3ddc62', '#0c0d0c'],
    ['pink', 'Pink', '#e0487e', '#fbf0f3'],
    ['mono', 'Black', '#ffffff', '#000000'], ['mono-light', 'White', '#000000', '#ffffff'],
    ['amber', 'Amber', '#d96c0b', '#fbf4e8'],
  ];
  let theme = $state(localStorage.getItem('eqlim-theme') ?? 'light');
  $effect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem('eqlim-theme', theme);
  });

  let audio = $state({ outputs: [], output: '', error: '', needs_cable: false });
  let volume = $state(null);
  let askAutostart = $state(false);
  function answerAutostart(enabled) { askAutostart = false; backend.setAutostart(enabled); }

  $effect(() => backend.setBands($state.snapshot(bands)));
  $effect(() => backend.setLimiter($state.snapshot(lim)));
  $effect(() => backend.setBypass(bypass));
  $effect(() => localStorage.setItem('eqlim', JSON.stringify({ bands, lim, bypass })));

  onMount(() => { backend.onState((s) => (audio = s)); backend.onVolume((v) => (volume = v)); backend.shouldAskAutostart().then((v) => (askAutostart = v)); });
</script>

<div class="shell" class:off={bypass}>
  <header>
    <span class="logo"><i></i>eqlim</span>
    <span class="right">
      <span class="themes">
        {#each themes as [id, name, accent, back] (id)}
          <button class="dot" class:sel={theme === id} title={name} aria-label={name}
            style="background: linear-gradient(135deg, {back} 50%, {accent} 50%)" onclick={() => (theme = id)}></button>
        {/each}
      </span>
      {#if audio.error && !audio.needs_cable}<span class="err" title={audio.error}>{audio.error}</span>{/if}
      {#if volume && !audio.error}
        <span class="volume">
          <button class="mute" class:on={volume.muted} title={volume.muted ? 'Unmute' : 'Mute'}
            onclick={() => { volume.muted = !volume.muted; backend.setMute(volume.muted); }}>{volume.muted ? '🔇' : '🔊'}</button>
          <input type="range" min="0" max="100" step="1" aria-label="Volume" value={Math.round(volume.level * 100)}
            oninput={(e) => { volume = { level: e.currentTarget.value / 100, muted: false }; backend.setVolume(volume.level); }} />
          <b>{Math.round(volume.level * 100)}</b>
        </span>
      {/if}
      {#if audio.outputs.length}
        <select value={audio.output} onchange={(e) => backend.setOutput(e.currentTarget.value)}>
          {#each audio.outputs as o (o.id)}<option value={o.id}>{o.name}</option>{/each}
        </select>
      {/if}
      <button class="pill" class:on={!bypass} onclick={() => (bypass = !bypass)}>{bypass ? 'Off' : 'On'}</button>
    </span>
  </header>
  {#if audio.needs_cable}
    <div class="notice">
      {#if audio.installing}
        <span>In the VB-CABLE window click <b>Install Driver</b>, then <b>restart your PC</b> and open eqlim again.</span>
      {:else}
        <span>eqlim needs <b>VB-CABLE</b> by VB-Audio (<button class="link" onclick={() => backend.openCableSite()}>www.vb-cable.com</button>).
          It is donationware: all participations are welcome. Install it once, then restart your PC.
          {#if audio.install_error}<em class="err">{audio.install_error}</em>{/if}</span>
        <button class="pill on" onclick={() => backend.installCable()}>Install VB-Cable</button>
      {/if}
    </div>
  {/if}
  {#if askAutostart && audio.outputs.length && !audio.needs_cable}
    <div class="overlay">
      <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="autostart-title">
        <h3 id="autostart-title">Start eqlim with Windows?</h3>
        <p>It will start quietly in the system tray. You can change this later in the tray menu.</p>
        <div><button class="pill" onclick={() => answerAutostart(false)}>Not now</button>
          <button class="pill on" onclick={() => answerAutostart(true)}>Enable</button></div>
      </div>
    </div>
  {/if}
  <main>
    <section class="card eq">
      <EqCurve bind:bands />
      <button class="reset" title="Set all bands to 0 dB" onclick={() => (bands = defaultBands())}>Reset EQ</button>
    </section>
    <section class="card lim"><Limiter bind:lim /></section>
  </main>
</div>

<style>
  .shell { height: 100%; display: flex; flex-direction: column; padding: 14px 16px 16px; gap: 12px; transition: opacity .25s; }
  .shell.off main { opacity: .45; filter: grayscale(.6); }
  header { display: flex; justify-content: space-between; align-items: center; }
  .right { display: flex; align-items: center; gap: 10px; min-width: 0; }
  select { border: 1px solid var(--line); background: var(--surface); border-radius: 999px; padding: 5px 10px; max-width: 170px; font: inherit; color: var(--muted); }
  .notice { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 10px 14px; border-radius: 12px; background: var(--accent-soft); }
  .link { border: 0; background: none; padding: 0; color: var(--accent); text-decoration: underline; }
  .overlay { position: fixed; inset: 0; z-index: 10; display: grid; place-items: center; background: rgba(10,10,14,.45); }
  .dialog { width: 340px; padding: 20px 22px; border-radius: 16px; background: var(--surface); border: 1px solid var(--line); box-shadow: 0 16px 48px rgba(0,0,0,.3); }
  .dialog h3 { margin: 0 0 8px; font-size: 15px; }
  .dialog p { margin: 0 0 16px; color: var(--muted); font-size: 13px; }
  .dialog div { display: flex; justify-content: flex-end; gap: 8px; }
  .themes { display: flex; gap: 6px; }
  .dot { width: 18px; height: 18px; padding: 0; border-radius: 50%; border: 1px solid var(--line); }
  .dot.sel { outline: 2px solid var(--accent); outline-offset: 2px; }
  .volume { display: flex; align-items: center; gap: 6px; }
  .volume input { width: 100px; accent-color: var(--accent); }
  .volume b { width: 26px; text-align: right; font-variant-numeric: tabular-nums; }
  .mute { border: 0; background: none; padding: 0 2px; }
  .mute.on { opacity: .6; }
  .eq { position: relative; }
  .reset { position: absolute; top: 10px; right: 12px; border: 1px solid var(--line); background: var(--surface); border-radius: 999px; padding: 3px 11px; font-size: 11px; color: var(--muted); }
  .reset:hover { color: var(--accent); border-color: var(--accent); }
  .err { color: #d8365d; font-size: 12px; max-width: 360px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .logo { display: flex; align-items: center; gap: 8px; font-weight: 650; font-size: 15px; letter-spacing: .2px; }
  .logo i { width: 12px; height: 12px; border-radius: 4px; background: linear-gradient(135deg, var(--accent2), var(--accent)); }
  .pill { border: 1px solid var(--line); background: var(--surface); border-radius: 999px; padding: 5px 14px; color: var(--muted); }
  .pill.on { background: var(--accent); border-color: var(--accent); color: var(--on-accent, #fff); }
  main { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 230px; gap: 12px; transition: all .25s; }
  .card { background: var(--card); backdrop-filter: blur(18px) saturate(1.2); border: 1px solid var(--card-line); border-radius: 16px; box-shadow: var(--shadow); min-height: 0; overflow: hidden; }
</style>
