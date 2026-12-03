<script lang="ts">
  // Ajustes generales de Quark (la ruedita del riel). Secciones a la izquierda, planas (§12).
  import Icon from "./Icon.svelte";
  import { api, type JavaSource, type JavaPreset, type StorageUsage } from "$lib/api";
  import { hueHex, mb, store, tintFor } from "$lib/store.svelte";
  import { PRESETS, PRESET_DESC, RAM_MAX, RAM_MIN, SOURCE_INFO, SOURCE_ORDER, gb } from "$lib/java";
  import { untrack } from "svelte";

  type Section = "java" | "play" | "storage" | "appearance" | "language" | "security" | "about";
  const SECTIONS: [Section, string][] = [
    ["java", "Java y memoria"],
    ["play", "Al jugar"],
    ["storage", "Almacenamiento"],
    ["appearance", "Apariencia"],
    ["language", "Idioma"],
    ["security", "Seguridad"],
    ["about", "Acerca de"],
  ];
  const initial = store.view.name === "settings" ? store.view.section : undefined;
  let section = $state<Section>((SECTIONS.find(([k]) => k === initial)?.[0] ?? "java") as Section);

  const s = $derived(store.settings!);

  // --- Java y memoria ---
  let ram = $state(untrack(() => store.settings?.ramMb ?? 4096));
  let args = $state(untrack(() => store.settings?.javaArgs ?? ""));
  let argsError = $state<string | null>(null);
  let srcMenu = $state(false);
  const inheriting = $derived(store.profiles.filter((p) => p.memGlobal || p.javaGlobal).length);

  const save = (patch: Parameters<typeof store.saveSettings>[0]) => store.saveSettings(patch).catch(() => {});
  async function saveArgs() {
    const a = args.trim();
    if (a === s.javaArgs) return (argsError = null);
    try {
      await store.saveSettings({ javaArgs: a });
      argsError = null;
    } catch (e) {
      argsError = String(e);
    }
  }
  function pickSource(src: JavaSource) {
    srcMenu = false;
    if (src !== s.javaSource) save({ javaSource: src });
  }

  // --- Almacenamiento ---
  let usage = $state<StorageUsage | null>(null);
  let usageError = $state<string | null>(null);
  let confirmClear = $state(false);
  let clearing = $state(false);
  let freed = $state<number | null>(null);
  $effect(() => {
    if (section !== "storage") return;
    untrack(loadUsage);
  });
  function loadUsage() {
    usage = null;
    usageError = null;
    api.storageUsage().then((u) => (usage = u)).catch((e) => (usageError = String(e)));
  }
  const total = $derived(usage ? usage.instances + usage.libraries + usage.assets + usage.runtimes + usage.caches : 0);
  const size = (b: number) => (b >= 1073741824 ? `${(b / 1073741824).toFixed(1).replace(".", ",")} GB` : `${mb(b).replace(".", ",")} MB`);
  async function clearCache() {
    clearing = true;
    try {
      freed = await api.storageClearCache();
      confirmClear = false;
      loadUsage();
    } catch (e) {
      confirmClear = false;
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      clearing = false;
    }
  }

  // --- Apariencia ---
  const HUES = Array.from({ length: 24 }, (_, i) => i * 15);
  const RAINBOW = `linear-gradient(90deg, ${Array.from({ length: 13 }, (_, i) => hueHex(i * 30)).join(", ")})`;
  let hueDraft = $state<number | null>(null);
  const shownHue = $derived(hueDraft ?? s.accentHue ?? store.current?.hue ?? 230);
  const hueDist = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
  async function setHue(h: number | null) {
    hueDraft = null;
    await save({ accentHue: h });
    tintFor(store.current);
  }
  function dragHue(e: Event) {
    hueDraft = Number((e.currentTarget as HTMLInputElement).value);
    // Vista previa en vivo del acento, sin guardar todavía.
    tintFor({ ...(store.current ?? store.profiles[0]), hue: hueDraft } as never);
  }

  const ON_LAUNCH: ["stay" | "minimize" | "close", string, string][] = [
    ["stay", "Quedarse abierto", "Quark sigue abierto mientras jugás."],
    ["minimize", "Minimizarse", "Quark se minimiza al abrir el juego y vuelve cuando lo cerrás."],
    ["close", "Cerrarse", "Quark se cierra al abrir el juego."],
  ];

  const NODES = ["Microsoft (navegador)", "Xbox Live", "XSTS", "Minecraft Services", "Licencia"];
  const reached = $derived(!store.account ? 0 : store.account.status === "pending_mojang" ? 3 : 5);

  function onWindowClick(e: MouseEvent) {
    if (srcMenu && !(e.target as Element).closest(".jsel")) srcMenu = false;
  }
</script>

<svelte:window onclick={onWindowClick} />

<section class="view">
  <div class="grid">
    <aside class="h-settings-nav">
      <div><span class="h-tag">AJUSTES</span><h2>Quark</h2></div>
      <div class="nav">
        {#each SECTIONS as [key, label] (key)}
          <button class="facet" class:on={section === key} onclick={() => (section = key)}>{label}</button>
        {/each}
      </div>
      <div class="spacer"></div>
      <span class="h-readout dim">QUARK {store.info?.version ?? ""}</span>
    </aside>

    <div class="main h-settings-grid">
      {#if !s}
        <p class="sub">Cargando…</p>
      {:else if section === "java"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Java y memoria</h3></div>
          <p class="sub lead">Lo que usan los perfiles con "Usar lo general" encendido ({inheriting} {inheriting === 1 ? "perfil" : "perfiles"}). La versión de Java es siempre la que pide cada versión de Minecraft; para fijar otra, hacelo en el perfil.</p>
          <div class="h-settings-row">
            <div><div class="rt">Memoria</div><div class="sub">Para Vanilla alcanzan 2–4 GB; con muchos mods, 6–8 GB.</div></div>
            <div class="ram">
              <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} bind:value={ram}
                style="--fill:{((ram - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" onchange={() => ram !== s.ramMb && save({ ramMb: ram })} aria-label="Memoria general" />
              <span class="h-readout"><span class="hot">{gb(ram)}</span></span>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">Distribución</div><div class="sub">Qué Java corre el juego.</div></div>
            <div class="jcol">
              <div class="h-select jsel">
                <button class="h-select-btn" class:open={srcMenu} onclick={() => (srcMenu = !srcMenu)} aria-label="Distribución de Java">
                  <span>{SOURCE_INFO[s.javaSource].label}</span><span class="h-select-chev"><Icon name="chev" size={12} /></span>
                </button>
                {#if srcMenu}
                  <div class="h-select-menu" role="listbox">
                    {#each SOURCE_ORDER as src (src)}
                      <button class="h-select-opt jopt" class:active={s.javaSource === src} role="option" aria-selected={s.javaSource === src} onclick={() => pickSource(src)}>
                        <span class="jl"><b>{SOURCE_INFO[src].label}</b><span class="sub">{src === "path" ? "El instalado en la PC que mejor sirva para cada versión de Minecraft." : SOURCE_INFO[src].desc}</span></span>
                        {#if s.javaSource === src}<Icon name="check" size={13} />{/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
              <p class="sub jdesc">{s.javaSource === "path" ? "Cada perfil usa el Java de la PC más cercano a lo que pide su versión de Minecraft." : SOURCE_INFO[s.javaSource].desc}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">Arranque</div><div class="sub">Cómo maneja Java la memoria.</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each PRESETS as [key, label] (key)}
                  <button class="h-segment-btn" class:active={s.javaPreset === key} onclick={() => key !== s.javaPreset && save({ javaPreset: key as JavaPreset })}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">{PRESET_DESC[s.javaPreset]}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">Argumentos propios</div><div class="sub">Se suman después del arranque y lo pisan.</div></div>
            <div class="jcol">
              <input class="h-input mono" class:bad={argsError} placeholder="-XX:+UseStringDeduplication" spellcheck="false"
                bind:value={args} onblur={saveArgs} onkeydown={(e) => e.key === "Enter" && saveArgs()} aria-label="Argumentos de Java generales" />
              {#if argsError}<p class="sub jerr">{argsError}</p>{/if}
            </div>
          </div>
        </div>
      {:else if section === "play"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Al jugar</h3></div>
          <div class="h-settings-row top">
            <div><div class="rt">Al abrir el juego</div><div class="sub">Qué hace Quark mientras jugás.</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each ON_LAUNCH as [key, label] (key)}
                  <button class="h-segment-btn" class:active={s.onLaunch === key} onclick={() => key !== s.onLaunch && save({ onLaunch: key })}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">
                {ON_LAUNCH.find(([k]) => k === s.onLaunch)?.[2]}
                {#if s.onLaunch === "close"}<span class="jwarn"> Si Quark se cierra, no se cuenta el tiempo jugado ni las sesiones, y no queda el registro.</span>{/if}
              </p>
            </div>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">Abrir el registro si el juego falla</div><div class="sub">Cuando Minecraft se cierra con un error, Quark muestra el registro de ese perfil.</div></div>
            <button class="h-toggle" role="switch" aria-checked={s.openLogOnCrash} aria-label="Abrir el registro si el juego falla" onclick={() => save({ openLogOnCrash: !s.openLogOnCrash })}></button>
          </div>
        </div>
      {:else if section === "storage"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Almacenamiento</h3></div>
          <div class="h-settings-row">
            <div class="grow"><div class="rt">Carpeta de datos</div><div class="sub path selectable">{store.info?.dataDir ?? ""}</div></div>
            <button class="btn-txt" onclick={() => api.openDataDir()}><Icon name="folder" size={13} />Abrir carpeta</button>
          </div>
          {#if usageError}
            <p class="sub jerr">{usageError}</p>
          {:else if !usage}
            <p class="sub">Midiendo…</p>
          {:else}
            <div class="use">
              <div class="bar">
                {#each [["instances", usage.instances], ["libraries", usage.libraries], ["assets", usage.assets], ["runtimes", usage.runtimes], ["caches", usage.caches]] as [k, v] (k)}
                  <span class="seg {k}" style="flex:{Math.max(Number(v), 1)}"></span>
                {/each}
              </div>
              <div class="legend">
                <span><i class="instances"></i>Perfiles (mundos, mods, capturas)<b>{size(usage.instances)}</b></span>
                <span><i class="libraries"></i>Versiones y librerías<b>{size(usage.libraries)}</b></span>
                <span><i class="assets"></i>Assets del juego<b>{size(usage.assets)}</b></span>
                <span><i class="runtimes"></i>Java<b>{size(usage.runtimes)}</b></span>
                <span><i class="caches"></i>Cachés<b>{size(usage.caches)}</b></span>
                <span class="tot">Total<b>{size(total)}</b></span>
              </div>
            </div>
          {/if}
          <div class="h-settings-row">
            <div><div class="rt">Limpiar caché</div><div class="sub">Miniaturas, íconos de mods, instaladores y Javas que ningún perfil usa. Se vuelven a bajar si hacen falta.{#if freed !== null} <span class="ok">Se liberaron {size(freed)}.</span>{/if}</div></div>
            <button class="btn-txt" disabled={!usage || clearing} onclick={() => (confirmClear = true)}><Icon name="trash" size={13} />Limpiar</button>
          </div>
        </div>
      {:else if section === "appearance"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Apariencia</h3></div>
          <div class="h-settings-row top">
            <div><div class="rt">Color de la app</div><div class="sub">{s.accentHue == null ? "Sigue al perfil elegido." : "Un color fijo para toda la app."}</div></div>
            <div class="jcol">
              <div class="h-segment">
                <button class="h-segment-btn" class:active={s.accentHue == null} onclick={() => s.accentHue != null && setHue(null)}>El del perfil</button>
                <button class="h-segment-btn" class:active={s.accentHue != null} onclick={() => s.accentHue == null && setHue(shownHue)}>Fijo</button>
              </div>
              {#if s.accentHue != null}
                <div class="h-swatches">
                  {#each HUES as h (h)}
                    <button class="h-swatch" class:selected={hueDist(h, shownHue) < 7.5} style="--sw:{hueHex(h)}" aria-label="Tono {h}" onclick={() => setHue(h)}></button>
                  {/each}
                </div>
                <div class="hue-row">
                  <input class="hue" type="range" min="0" max="359" step="1" value={shownHue} style="--rainbow:{RAINBOW};--sw:{hueHex(shownHue)}"
                    aria-label="Tono libre" oninput={dragHue} onchange={() => hueDraft !== null && setHue(hueDraft)} />
                  <span class="h-readout"><span class="hot">{shownHue}°</span></span>
                </div>
              {/if}
              <button class="link" onclick={() => setHue(null)} disabled={s.accentHue == null}>Volver al color de Quark</button>
            </div>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">Reducir animaciones</div><div class="sub">El teseracto queda quieto y la fila de perfiles no se mueve sola. Si Windows pide menos movimiento, ya se respeta.</div></div>
            <button class="h-toggle" role="switch" aria-checked={s.reduceMotion} aria-label="Reducir animaciones" onclick={() => save({ reduceMotion: !s.reduceMotion })}></button>
          </div>
        </div>
      {:else if section === "language"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Idioma</h3></div>
          <div class="h-settings-row">
            <div><div class="rt">Idioma de Quark</div><div class="sub">Se cambia al momento. Lo que escriben Minecraft y los mods en el registro queda como viene.</div></div>
            <div class="h-segment">
              <button class="h-segment-btn" class:active={s.language !== "en"} onclick={() => s.language === "en" && save({ language: "es" })}>Español</button>
              <button class="h-segment-btn" class:active={s.language === "en"} onclick={() => s.language !== "en" && save({ language: "en" })}>English</button>
            </div>
          </div>
        </div>
      {:else if section === "security"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Cómo se protege tu cuenta</h3></div>
          <div class="flow">
            {#each NODES as n, i (n)}
              {#if i > 0}<span class="arr" class:hot={i < reached}></span>{/if}
              <span class="node" class:hot={i < reached}>{n}</span>
            {/each}
          </div>
          <div class="sec-list">
            <div class="sec"><Icon name="shield" size={18} /><div><b>Tu contraseña nunca pasa por Quark</b><span>El inicio de sesión se hace en la página oficial de Microsoft, en tu navegador (OAuth con PKCE). La app solo recibe un permiso, no tu clave.</span></div></div>
            <div class="sec"><Icon name="shield" size={18} /><div><b>Sesión guardada en el Administrador de credenciales de Windows</b><span>Una por cuenta, protegida con tu usuario de Windows. En la carpeta de Quark solo quedan los nombres de las cuentas, sin tokens.</span></div></div>
            <div class="sec"><Icon name="shield" size={18} /><div><b>Sesión que se renueva sola</b><span>El permiso para jugar dura 24 horas y se pide uno nuevo al lanzar. Si Microsoft lo revoca, te lo avisamos.</span></div></div>
            <div class="sec"><Icon name="check" size={18} /><div><b>Descargas verificadas</b><span>Cada archivo del juego se compara con su hash SHA-1 antes de usarse.</span></div></div>
          </div>
        </div>
      {:else}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>Acerca de</h3></div>
          <div class="h-settings-row">
            <div><div class="rt">Quark {store.info?.version ?? ""}</div><div class="sub">Launcher de Minecraft: Java Edition. Línea Hadron.</div></div>
            <button class="btn-txt" onclick={() => api.openUrl("https://github.com/Mauri9291/quark-launcher")}><Icon name="external" size={13} />Repositorio</button>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">Actualizaciones</div><div class="sub">Pronto: Quark va a poder buscar y bajar sus versiones nuevas.</div></div>
            <button class="btn-txt" disabled>Buscar actualizaciones</button>
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

{#if confirmClear && usage}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && !clearing && (confirmClear = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cclr">
      <span class="h-tag">CONFIRMAR</span>
      <h2 id="cclr">¿Limpiar la caché?</h2>
      <p class="sub">Se borran hasta {size(usage.caches)} de cachés, más los Javas que ningún perfil usa. Tus mundos, mods y perfiles no se tocan.</p>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus disabled={clearing} onclick={() => (confirmClear = false)}>Cancelar</button>
        <button class="btn-txt danger-fill" disabled={clearing} onclick={clearCache}>{clearing ? "Limpiando…" : "Limpiar"}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .grid { display: grid; grid-template-columns: 190px 1fr; height: 100%; min-height: 0; }
  .h-settings-nav { display: flex; flex-direction: column; gap: 16px; }
  .nav { display: flex; flex-direction: column; gap: 2px; }
  .facet { display: flex; align-items: center; padding: 6px 8px; border-radius: 8px; font-size: 12px; color: var(--muted); text-align: left; }
  .facet:hover { color: var(--text); }
  .facet.on { color: var(--accent-text); background: rgba(var(--accent-rgb), .14); }
  .spacer { flex: 1; }
  .main { overflow-y: auto; padding: 22px 30px 30px; }
  .main .h-settings-section { margin-bottom: 18px; max-width: 760px; }
  .lead { font-size: 12px; margin: 6px 0 4px; line-height: 1.5; }
  .rt { font-size: 13px; font-weight: 600; }
  .grow { flex: 1; min-width: 0; }
  .path { font-family: var(--font-hud); font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ram { display: flex; align-items: center; gap: 12px; width: 320px; }
  .ram .h-slider { flex: 1; }
  .ram .h-readout { width: 64px; justify-content: flex-end; }
  .h-settings-row.top { align-items: start; }
  .jcol { width: 360px; flex: none; display: flex; flex-direction: column; gap: 8px; }
  .jdesc { font-size: 12px; margin: 0; }
  .jerr { font-size: 12px; margin: 0; color: var(--signal-danger-text); }
  .jwarn { color: #fde68a; }
  .ok { color: var(--accent-text); }
  .h-input.mono { width: 100%; font-family: var(--font-hud); font-size: 12px; }
  .h-input.bad { border-color: var(--signal-danger-text); }
  .jsel .h-select-btn { font-size: 12.5px; font-weight: 600; }
  .jsel .h-select-menu { max-height: none; min-width: 0; }
  .jopt { white-space: normal; padding: 9px 10px; }
  .jl { display: flex; flex-direction: column; gap: 2px; min-width: 0; text-align: left; }
  .jl b { font-size: 12.5px; font-weight: 600; }
  .jl .sub { font-size: 11px; }
  .link { align-self: flex-start; font-size: 12px; color: var(--accent-text); padding: 0; }
  .link:disabled { color: var(--muted); opacity: .6; cursor: default; }

  /* Uso del disco: una barra hundida partida por categoría + leyenda */
  .use { display: flex; flex-direction: column; gap: 12px; padding: 12px 2px 14px; border-bottom: 1px solid rgba(255,255,255,.05); }
  .bar { display: flex; gap: 2px; height: 10px; border-radius: var(--r-pill); overflow: hidden; background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .seg { min-width: 3px; }
  .legend { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 22px; font-size: 12px; color: var(--muted); }
  .legend span { display: flex; align-items: center; gap: 8px; }
  .legend b { margin-left: auto; font-family: var(--font-hud); font-size: 11px; color: var(--text); font-weight: 600; }
  .legend i { width: 8px; height: 8px; border-radius: 2px; flex: none; }
  .legend .tot { color: var(--text); font-weight: 600; }
  .instances { background: rgba(var(--accent-rgb), .95); }
  .libraries { background: rgba(var(--accent-rgb), .6); }
  .assets { background: rgba(var(--accent-rgb), .38); }
  .runtimes { background: rgba(255,255,255,.35); }
  .caches { background: rgba(255,255,255,.16); }

  .h-swatches { display: grid; grid-template-columns: repeat(12, 22px); gap: 8px 8px; }
  .h-swatch { width: 22px; height: 22px; }
  .hue-row { display: flex; align-items: center; gap: 12px; }
  .hue-row .h-readout { width: 44px; justify-content: flex-end; }
  .hue {
    -webkit-appearance: none; appearance: none; flex: 1; height: 8px; border-radius: var(--r-pill);
    background: var(--rainbow); box-shadow: var(--shadow-sunken); outline: none; cursor: pointer;
  }
  .hue::-webkit-slider-thumb {
    -webkit-appearance: none; appearance: none; width: 16px; height: 16px; border-radius: var(--r-pill);
    background: var(--sw); border: 2px solid #fff; box-shadow: 0 2px 6px rgba(0,0,0,.5);
  }

  .flow { display: flex; align-items: center; flex-wrap: wrap; row-gap: 8px; margin: 12px 0 4px; }
  .flow .node { padding: 6px 10px; border-radius: 8px; font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); border: 1px solid var(--line); background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .flow .node.hot { color: var(--accent-text); border-color: rgba(var(--accent-rgb), .4); }
  .flow .arr { width: 22px; height: 1px; background: var(--line); }
  .flow .arr.hot { background: linear-gradient(90deg, rgba(var(--accent-rgb), .1), rgba(var(--accent-rgb), .7)); }
  .sec-list { display: flex; flex-direction: column; }
  .sec { display: grid; grid-template-columns: 22px 1fr; gap: 12px; padding: 11px 2px; border-bottom: 1px solid rgba(255,255,255,.05); font-size: 12.5px; }
  .sec:last-child { border-bottom: none; }
  .sec :global(svg) { color: var(--accent); filter: drop-shadow(0 0 5px rgba(var(--accent-rgb), .6)); margin-top: 1px; }
  .sec b { font-weight: 600; }
  .sec span { display: block; font-size: 11.5px; color: var(--muted); margin-top: 2px; line-height: 1.45; }
  .confirm { width: 420px; padding: 22px; display: flex; flex-direction: column; gap: 12px; }
  .m-actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
