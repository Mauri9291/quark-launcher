<script lang="ts">
  import ContentList from "./ContentList.svelte";
  import Icon from "./Icon.svelte";
  import IconEditor from "./IconEditor.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import Readout from "./Readout.svelte";
  import Tesseract from "./Tesseract.svelte";
  import { api, type ContentKind, type JavaOptions, type JavaPreset, type JavaSource, type Profile } from "$lib/api";
  import { ago, loaderLabel, store } from "$lib/store.svelte";
  import { tick, untrack } from "svelte";
  import { PRESETS, PRESET_DESC, RAM_MAX, RAM_MIN, SOURCE_INFO, SOURCE_ORDER, gb } from "$lib/java";

  let { p }: { p: Profile } = $props();

  let tab = $state<"content" | "logs" | "settings">(untrack(() => store.profileTab));
  let confirmDelete = $state(false);
  let editIcon = $state(false);
  let ram = $state(4096);
  let args = $state("");
  let contentKind = $state<ContentKind>("mod");
  let argsError = $state<string | null>(null);
  let logBox = $state<HTMLDivElement>();
  let stick = true;

  // Derivado aparte: un refresh trae un objeto nuevo del mismo perfil y no tiene que contar como cambio.
  const pid = $derived(p.id);
  const t = $derived(store.task(p.id));
  const busy = $derived(t.state !== "stopped");
  const logs = $derived(store.logs[p.id] ?? []);
  const instrument = $derived(t.state === "running" ? "running" : busy ? "installing" : "idle");
  const progress = $derived(t.state === "launching" ? 1 : t.progress && t.progress.bytes_total ? t.progress.bytes_done / t.progress.bytes_total : 0);

  $effect(() => {
    // Al cambiar de perfil: traer su registro y su RAM.
    const id = pid;
    // Solo al cambiar de perfil: un refresh (cambiar el arranque, cerrar el juego) no tiene
    // que pisar lo que se está escribiendo ni borrar el error.
    untrack(() => {
      ram = p.ramMb;
      args = p.javaArgs ?? "";
      argsError = null;
    });
    if (!store.logs[id]) store.loadLogs(id);
  });

  // Seguir el final del registro mientras el usuario no haya subido.
  $effect(() => {
    void logs.length;
    if (stick && logBox) tick().then(() => logBox && (logBox.scrollTop = logBox.scrollHeight));
  });
  const onScroll = () => {
    if (logBox) stick = logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 30;
  };

  const lineClass = (l: string) =>
    l.startsWith("[Quark]") ? "k" : /\/(WARN|WARNING)\]/.test(l) ? "w" : /\/(ERROR|FATAL)\]|Exception|^\s+at /.test(l) ? "e" : "";

  async function saveRam() {
    if (ram === p.ramMb) return;
    await api.updateProfile(p.id, { ramMb: ram });
    await store.refresh();
  }

  const preset = $derived<JavaPreset>(p.javaPreset ?? "balanced");

  async function savePreset(key: JavaPreset) {
    if (key === preset) return;
    await api.updateProfile(p.id, { javaPreset: key });
    await store.refresh();
  }

  async function saveArgs() {
    const a = args.trim();
    if (a === (p.javaArgs ?? "")) return (argsError = null);
    try {
      await api.updateProfile(p.id, { javaArgs: a });
      argsError = null;
      await store.refresh();
    } catch (e) {
      argsError = String(e);
    }
  }

  // --- Java: distribución y versión ---
  let jopts = $state<JavaOptions | null>(null);
  let jerr = $state<string | null>(null);
  let srcMenu = $state(false);
  let pathInput = $state("");
  let pathError = $state<string | null>(null);
  const source = $derived<JavaSource>(p.javaSource ?? "mojang");
  const major = $derived(p.javaMajor ?? null);
  const srcMajors = $derived(jopts?.sources.find((s) => s.source === source)?.majors ?? []);
  /** La versión que se va a usar de verdad (la elegida o la que pide Minecraft). */
  const effMajor = $derived(major ?? jopts?.required ?? null);
  const effDownloaded = $derived(srcMajors.find((m) => m.major === effMajor)?.downloaded ?? null);

  // Las opciones se piden al abrir Ajustes (buscar Javas en la PC lleva un momento).
  $effect(() => {
    if (tab !== "settings") return;
    const id = pid;
    untrack(() => {
      jopts = null;
      jerr = null;
      api.javaOptions(id).then((o) => id === pid && (jopts = o)).catch((e) => (jerr = String(e)));
    });
  });

  async function saveSource(s: JavaSource) {
    srcMenu = false;
    if (s === source) return;
    try {
      await api.updateProfile(p.id, { javaSource: s });
      // Primera vez con "de la PC": el más cercano a lo que pide Minecraft.
      if (s === "path" && !p.javaPath && jopts) {
        const best = jopts.detected.filter((f) => f.major >= jopts!.required).sort((a, b) => a.major - b.major)[0];
        if (best) await api.updateProfile(p.id, { javaPath: best.path });
      }
      await store.refresh();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }

  async function saveMajor(m: number) {
    if ((m || null) === major) return;
    await api.updateProfile(p.id, { javaMajor: m });
    await store.refresh();
  }

  async function savePath(path: string) {
    path = path.trim();
    if (!path) return;
    try {
      await api.updateProfile(p.id, { javaPath: path });
      pathError = null;
      pathInput = "";
      await store.refresh();
    } catch (e) {
      pathError = String(e);
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (srcMenu && !(e.target as Element).closest(".jsel")) srcMenu = false;
  }

  // --- Usar lo general ---
  const gs = $derived(store.settings);
  /** Apagar "Usar lo general" copia lo general al perfil como punto de partida. */
  async function setMemGlobal(on: boolean) {
    const patch: Parameters<typeof api.updateProfile>[1] = { memGlobal: on };
    if (!on && gs) {
      patch.ramMb = gs.ramMb;
      ram = gs.ramMb;
    }
    await api.updateProfile(p.id, patch);
    await store.refresh();
  }
  async function setJavaGlobal(on: boolean) {
    const patch: Parameters<typeof api.updateProfile>[1] = { javaGlobal: on };
    if (!on && gs) {
      patch.javaPreset = gs.javaPreset;
      patch.javaArgs = gs.javaArgs;
      // "De la PC" general no tiene ruta: el perfil arranca con Mojang y elige después.
      patch.javaSource = gs.javaSource === "path" ? "mojang" : gs.javaSource;
      args = gs.javaArgs;
    }
    try {
      await api.updateProfile(p.id, patch);
      await store.refresh();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }
  const openGeneral = () => (store.view = { name: "settings", section: "java" });

  async function doDelete() {
    try {
      await api.deleteProfile(p.id);
      confirmDelete = false;
      store.view = { name: "library" };
      await store.refresh();
    } catch (e) {
      confirmDelete = false;
      store.banner = { kind: "warn", text: String(e) };
    }
  }

</script>

<svelte:window onclick={onWindowClick} onkeydown={(e) => e.key === "Escape" && (srcMenu = false)} />

<section class="view">
  <div class="ihead">
    <Tesseract size={92} state={instrument} {progress} />
    <div class="meta">
      <div class="chips">
        <span class="src">{p.mcVersion}</span>
        <span class="src">{loaderLabel(p)}</span>
        <span class="sub">{ago(p.lastPlayed)}</span>
      </div>
      <div class="title">
        <button class="ico-btn" title="Cambiar icono y color" aria-label="Cambiar icono y color" onclick={() => (editIcon = true)}>
          <ProfileIcon {p} size={40} />
          <span class="ico-edit"><Icon name="image" size={15} /></span>
        </button>
        <h1>{p.name}</h1>
      </div>
      <Readout {p} />
    </div>
    <div class="actions">
      <button class="h-btn" title="Abrir carpeta del juego" aria-label="Abrir carpeta del juego" onclick={() => api.openGameDir(p.id)}><Icon name="folder" /></button>
      {#if !p.installed && !busy}
        <button class="h-btn" title="Descargar sin jugar" aria-label="Descargar sin jugar" onclick={() => store.install(p.id)}><Icon name="download" /></button>
      {/if}
      {#if t.state === "running"}
        <button class="h-btn danger on" title="Cerrar el juego" aria-label="Cerrar el juego" onclick={() => store.stop(p.id)}><Icon name="stop" /></button>
      {:else}
        <button class="h-primary" title="Jugar" aria-label="Jugar" disabled={busy} onclick={() => store.play(p.id)}><Icon name="play" size={20} /></button>
      {/if}
    </div>
  </div>

  <div class="tabs">
    <button class="h-tab" class:active={tab === "content"} onclick={() => (tab = "content")}>Contenido</button>
    <button class="h-tab" class:active={tab === "logs"} onclick={() => (tab = "logs")}>Registro</button>
    <button class="h-tab" class:active={tab === "settings"} onclick={() => (tab = "settings")}>Ajustes</button>
    <div class="spacer"></div>
    {#if tab === "content"}
      <button class="btn-txt" onclick={() => (store.view = { name: "explore", profileId: p.id, kind: contentKind })}><Icon name="plus" size={13} stroke={2} />Agregar contenido</button>
    {/if}
  </div>

  <div class="scroll">
    {#if tab === "content"}
      <ContentList {p} bind:kind={contentKind} />
    {:else if tab === "logs"}
      {#if logs.length === 0}
        <p class="sub">Acá aparece lo que escribe Minecraft mientras corre. Todavía no hay nada.</p>
      {:else}
        <div class="logs selectable" bind:this={logBox} onscroll={onScroll}>
          {#each logs as l, i (i)}<div class={lineClass(l)}>{l}</div>{/each}
        </div>
      {/if}
    {:else}
      <div class="settings">
        <div class="h-settings-section">
          <h3>Juego</h3>
          <div class="h-settings-row">
            <div><div class="rt">Versión</div><div class="sub">Quilt y Forge llegan después.</div></div>
            <span class="src">{p.mcVersion} · {loaderLabel(p)}{p.loaderVersion ? ` ${p.loaderVersion}` : ""}</span>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">Usar la memoria general</div><div class="sub">La de Ajustes → Java y memoria{gs ? ` (${gb(gs.ramMb)})` : ""}. <button class="link" onclick={openGeneral}>Cambiarla</button></div></div>
            <button class="h-toggle" role="switch" aria-checked={!!p.memGlobal} aria-label="Usar la memoria general" disabled={busy} onclick={() => setMemGlobal(!p.memGlobal)}></button>
          </div>
          <div class="h-settings-row" class:inherited={p.memGlobal}>
            <div><div class="rt">Memoria asignada</div><div class="sub">{p.memGlobal ? "Viene de los ajustes generales." : "Para Vanilla alcanzan 2–4 GB; con muchos mods, 6–8 GB."}</div></div>
            <div class="ram">
              {#if p.memGlobal && gs}
                <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} value={gs.ramMb} disabled
                  style="--fill:{((gs.ramMb - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" aria-label="Memoria general" />
                <span class="h-readout"><span>{gb(gs.ramMb)}</span></span>
              {:else}
                <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} bind:value={ram}
                  style="--fill:{((ram - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" onchange={saveRam} aria-label="Memoria asignada" />
                <span class="h-readout"><span class="hot">{gb(ram)}</span></span>
              {/if}
            </div>
          </div>
        </div>
        <div class="h-settings-section">
          <h3>Java</h3>
          <div class="h-settings-row">
            <div><div class="rt">Usar el Java general</div><div class="sub">Distribución, arranque y argumentos de Ajustes → Java y memoria. La versión es la que pide Minecraft {p.mcVersion}. <button class="link" onclick={openGeneral}>Cambiarlo</button></div></div>
            <button class="h-toggle" role="switch" aria-checked={!!p.javaGlobal} aria-label="Usar el Java general" disabled={busy} onclick={() => setJavaGlobal(!p.javaGlobal)}></button>
          </div>
          {#if p.javaGlobal && gs}
            <div class="h-settings-row inherited">
              <div><div class="rt">Distribución</div><div class="sub">Viene de los ajustes generales.</div></div>
              <span class="src">{SOURCE_INFO[gs.javaSource].label}</span>
            </div>
            <div class="h-settings-row inherited">
              <div><div class="rt">Arranque</div><div class="sub">Viene de los ajustes generales.</div></div>
              <span class="src">{PRESETS.find(([k]) => k === gs.javaPreset)?.[1]}{gs.javaArgs ? ` · ${gs.javaArgs}` : ""}</span>
            </div>
          {:else}
          <div class="h-settings-row top">
            <div><div class="rt">Distribución</div><div class="sub">Qué Java corre el juego. {jopts ? `Minecraft ${p.mcVersion} pide Java ${jopts.required}.` : ""}</div></div>
            <div class="jcol">
              <div class="h-select jsel">
                <button class="h-select-btn" class:open={srcMenu} disabled={busy} onclick={() => (srcMenu = !srcMenu)} aria-label="Distribución de Java">
                  <span>{SOURCE_INFO[source].label}</span><span class="h-select-chev"><Icon name="chev" size={12} /></span>
                </button>
                {#if srcMenu}
                  <div class="h-select-menu" role="listbox">
                    {#each SOURCE_ORDER as s (s)}
                      <button class="h-select-opt jopt" class:active={source === s} role="option" aria-selected={source === s} onclick={() => saveSource(s)}>
                        <span class="jl"><b>{SOURCE_INFO[s].label}</b><span class="sub">{SOURCE_INFO[s].desc}</span></span>
                        {#if source === s}<Icon name="check" size={13} />{/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
              <p class="sub jdesc">{SOURCE_INFO[source].desc}</p>
            </div>
          </div>
          {#if source !== "mojang" && source !== "path"}
            <div class="h-settings-row top">
              <div><div class="rt">Versión</div><div class="sub">Automática = la que pide Minecraft. Más vieja no se puede.</div></div>
              <div class="jcol">
                {#if !jopts}
                  <p class="sub jdesc">{jerr ?? "Cargando…"}</p>
                {:else}
                  <div class="h-segment majors">
                    <button class="h-segment-btn" class:active={major === null} disabled={busy} onclick={() => saveMajor(0)}>Auto · {jopts.required}</button>
                    {#each srcMajors as m (m.major)}
                      <button class="h-segment-btn" class:active={major === m.major} disabled={busy || m.major < jopts.required}
                        title={m.major < jopts.required ? `Minecraft ${p.mcVersion} necesita Java ${jopts.required} o más nuevo` : ""} onclick={() => saveMajor(m.major)}>{m.major}</button>
                    {/each}
                  </div>
                  <p class="sub jdesc">
                    {#if effMajor !== null && !srcMajors.some((m) => m.major === effMajor)}
                      <span class="jwarn">{SOURCE_INFO[source].label} no publica Java {effMajor}: elegí otra versión o distribución.</span>
                    {:else if effDownloaded}
                      Bajado: Java {effDownloaded}.
                    {:else}
                      Se baja la primera vez que juegues ({source === "graalvm" ? "~300 MB" : "~50 MB"}).
                    {/if}
                    {#if jopts.required === 8 && effMajor !== null && effMajor > 8}<span class="jwarn"> Las versiones anteriores a 1.17 suelen fallar con Java más nuevo que 8.</span>{/if}
                  </p>
                {/if}
              </div>
            </div>
          {/if}
          {#if source === "path"}
            <div class="h-settings-row top">
              <div><div class="rt">Java de la PC</div><div class="sub">Los que encontró Quark, o pegá la ruta a un <code>java.exe</code>.</div></div>
              <div class="jcol">
                {#if !jopts}
                  <p class="sub jdesc">{jerr ?? "Buscando Javas instalados…"}</p>
                {:else}
                  {#if jopts.detected.length}
                    <div class="found">
                      {#each jopts.detected as f (f.path)}
                        {@const low = f.major < jopts.required}
                        <button class="fopt" class:active={p.javaPath === f.path} disabled={busy || low} title={low ? `Minecraft ${p.mcVersion} necesita Java ${jopts.required} o más nuevo` : f.path} onclick={() => savePath(f.path)}>
                          <span class="fmaj">{f.major}</span>
                          <span class="jl"><b>{f.vendor}</b><span class="sub fpath">{f.version} · {f.path}</span></span>
                          {#if p.javaPath === f.path}<Icon name="check" size={13} />{/if}
                        </button>
                      {/each}
                    </div>
                  {:else}
                    <p class="sub jdesc">No se encontró ningún Java instalado.</p>
                  {/if}
                  <div class="prow">
                    <input class="h-input mono" placeholder="C:\…\bin\java.exe" spellcheck="false" bind:value={pathInput} disabled={busy}
                      onkeydown={(e) => e.key === "Enter" && savePath(pathInput)} aria-label="Ruta a java.exe" />
                    <button class="btn-txt" disabled={busy || !pathInput.trim()} onclick={() => savePath(pathInput)}>Usar</button>
                  </div>
                  {#if pathError}<p class="sub jerr">{pathError}</p>{:else if !p.javaPath}<p class="sub jdesc"><span class="jwarn">Elegí uno para poder jugar.</span></p>{/if}
                {/if}
              </div>
            </div>
          {/if}
          <div class="h-settings-row top">
            <div><div class="rt">Arranque</div><div class="sub">Cómo maneja Java la memoria. Los tres andan en cualquier PC.</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each PRESETS as [key, label] (key)}
                  <button class="h-segment-btn" class:active={preset === key} disabled={busy} onclick={() => savePreset(key)}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">{PRESET_DESC[preset]}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">Argumentos propios</div><div class="sub">Se suman después del arranque y lo pisan. Si elegís otro recolector (<code>-XX:+UseZGC</code>), Quark saca el suyo.</div></div>
            <div class="jcol">
              <input class="h-input mono" class:bad={argsError} placeholder="-XX:+UseStringDeduplication" spellcheck="false" disabled={busy}
                bind:value={args} onblur={saveArgs} onkeydown={(e) => e.key === "Enter" && saveArgs()} aria-label="Argumentos de Java propios" />
              {#if argsError}<p class="sub jerr">{argsError}</p>{:else if busy}<p class="sub jdesc">Se aplican la próxima vez que abras el juego.</p>{/if}
            </div>
          </div>
          {/if}
        </div>
        <div class="h-settings-section">
          <h3>Perfil</h3>
          <div class="h-settings-row">
            <div><div class="rt">Icono y color</div><div class="sub">Una textura de Minecraft, una imagen tuya o la inicial del nombre.</div></div>
            <button class="btn-txt" onclick={() => (editIcon = true)}><ProfileIcon {p} size={20} radius={5} />Cambiar</button>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">Borrar perfil</div><div class="sub">Se borran sus mundos y opciones. Las versiones y los assets descargados quedan para otros perfiles.</div></div>
            <button class="btn-txt danger" disabled={busy} onclick={() => (confirmDelete = true)}><Icon name="trash" size={13} />Borrar</button>
          </div>
        </div>
      </div>
    {/if}
  </div>
</section>

{#if editIcon}
  <IconEditor {p} onclose={() => (editIcon = false)} />
{/if}

{#if confirmDelete}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmDelete = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cdel">
      <span class="h-tag">CONFIRMAR</span>
      <h2 id="cdel">¿Borrar «{p.name}»?</h2>
      <p class="sub">Se borra la carpeta del perfil con todos sus mundos. No se puede deshacer.</p>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus onclick={() => (confirmDelete = false)}>Cancelar</button>
        <button class="btn-txt danger-fill" onclick={doDelete}>Borrar perfil</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .ihead { display: grid; grid-template-columns: 92px 1fr auto; gap: 18px; align-items: center; padding: 18px 26px 14px; }
  .meta { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
  .meta .chips { align-items: center; }
  .meta h1 { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .title { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .ico-btn { position: relative; padding: 0; border-radius: 11px; flex: none; transition: transform var(--t-press) ease; }
  .ico-btn:hover { transform: translateY(-1px); }
  .ico-edit {
    position: absolute; inset: 0; border-radius: inherit; display: grid; place-items: center; color: #fff;
    background: rgba(4,6,11,.55); opacity: 0; transition: opacity 140ms ease;
  }
  .ico-btn:hover .ico-edit, .ico-btn:focus-visible .ico-edit { opacity: 1; }
  .actions { display: flex; align-items: center; gap: 8px; }
  .actions .h-primary:disabled { opacity: .5; cursor: default; }
  .tabs { display: flex; gap: 6px; padding: 0 26px 12px; border-bottom: 1px solid var(--line-soft); }
  .scroll { padding-top: 14px; display: flex; flex-direction: column; }

  .logs {
    flex: 1; min-height: 200px; font-family: var(--font-hud); font-size: 11px; line-height: 1.65; color: #b8c2d6;
    padding: 14px 16px; border-radius: 12px; background: var(--bg-deep); box-shadow: var(--shadow-sunken);
    overflow: auto; user-select: text; white-space: pre-wrap; word-break: break-word;
  }
  .logs .w { color: var(--signal-warn); }
  .logs .e { color: var(--signal-danger-text); }
  .logs .k { color: var(--accent-text); }

  .settings { max-width: 720px; }
  .tabs { align-items: center; }
  .spacer { flex: 1; }
  .rt { font-size: 13px; font-weight: 600; }
  .ram { display: flex; align-items: center; gap: 12px; width: 320px; }
  .ram .h-slider { flex: 1; }
  .ram .h-readout { width: 64px; justify-content: flex-end; }
  .h-settings-row.top { align-items: start; }
  .jcol { width: 360px; flex: none; display: flex; flex-direction: column; gap: 8px; }
  .jcol .h-segment-btn:disabled { opacity: .5; cursor: default; }
  .jdesc { font-size: 12px; margin: 0; }
  .jerr { font-size: 12px; margin: 0; color: var(--signal-danger-text); }
  .h-input.mono { width: 100%; font-family: var(--font-hud); font-size: 12px; }
  .h-input.bad { border-color: var(--signal-danger-text); }
  code { font-family: var(--font-hud); font-size: 11px; }
  .jwarn { color: #fde68a; }
  .jsel .h-select-btn { font-size: 12.5px; font-weight: 600; }
  .jsel .h-select-menu { max-height: none; min-width: 0; }
  .jopt { white-space: normal; padding: 9px 10px; }
  .jl { display: flex; flex-direction: column; gap: 2px; min-width: 0; text-align: left; }
  .jl b { font-size: 12.5px; font-weight: 600; }
  .jl .sub { font-size: 11px; }
  .majors { grid-auto-columns: auto; }
  .majors .h-segment-btn { padding: 7px 11px; font-size: 12px; white-space: nowrap; }
  .majors .h-segment-btn:first-child { padding: 7px 13px; }
  .majors .h-segment-btn:disabled { opacity: .35; cursor: default; }
  /* Javas de la PC: lista hundida con la versión grande en un sello a la izquierda */
  .found { display: flex; flex-direction: column; gap: 2px; padding: 4px; border-radius: var(--r-md); background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .fopt { display: grid; grid-template-columns: 30px 1fr 14px; align-items: center; gap: 10px; padding: 7px 8px; border-radius: var(--r-sm); text-align: left; }
  .fopt:hover:not(:disabled) { background: rgba(255,255,255,.06); }
  .fopt.active { color: var(--accent-text); }
  .fopt:disabled { opacity: .4; cursor: default; }
  .fmaj { font-family: var(--font-hud); font-size: 12px; font-weight: 700; text-align: center; padding: 3px 0; border-radius: 7px; background: rgba(255,255,255,.06); }
  .fopt.active .fmaj { background: rgba(var(--accent-rgb), .2); }
  .fpath { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .prow { display: flex; gap: 8px; align-items: center; }
  .prow .h-input { flex: 1; min-width: 0; }
  .inherited { opacity: .55; }
  .link { font-size: inherit; color: var(--accent-text); padding: 0; }
  .link:hover { text-decoration: underline; }
  .confirm { width: 420px; padding: 22px; display: flex; flex-direction: column; gap: 12px; }
</style>
