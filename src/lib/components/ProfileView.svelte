<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import ContentList from "./ContentList.svelte";
  import Icon from "./Icon.svelte";
  import IconEditor from "./IconEditor.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import Readout from "./Readout.svelte";
  import Tesseract from "./Tesseract.svelte";
  import WorldsList from "./WorldsList.svelte";
  import VersionPicker from "./VersionPicker.svelte";
  import { api, type VChange, type VPlan, type ContentKind, type JavaOptions, type JavaPreset, type JavaSource, type Profile } from "$lib/api";
  import { ago, loaderLabel, store } from "$lib/store.svelte";
  import { tick, untrack } from "svelte";
  import { presets, PRESET_DESC, RAM_MAX, RAM_MIN, SOURCE_INFO, SOURCE_ORDER, gb } from "$lib/java";

  let { p }: { p: Profile } = $props();

  let tab = $state<"worlds" | "content" | "logs" | "settings">(untrack(() => store.profileTab));
  // Un pedido de pestaña con este perfil ya abierto (por ejemplo, el registro tras un error).
  $effect(() => {
    void store.profileTabSeq;
    untrack(() => {
      if (store.view.name === "profile" && store.view.id === p.id) tab = store.profileTab;
    });
  });
  let confirmDelete = $state(false);

  // --- Cambiar la versión de Minecraft ------------------------------------
  let pickOpen = $state(false);
  let pickVersion = $state("");
  let supported = $state<Set<string> | null>(null);
  let planning = $state<string | null>(null);
  let planError = $state<string | null>(null);
  let plan = $state<VPlan | null>(null);
  let showUpdates = $state(false);
  let applying = $state(false);
  /** Aviso después de cambiar (se va al cambiar de perfil). */
  let changed = $state<{ to: string; off: number } | null>(null);

  async function openPicker() {
    pickVersion = "";
    planError = null;
    store.loadManifest();
    supported = null;
    pickOpen = true;
    try {
      const list = await api.loaderMcVersions(p.loader);
      supported = list ? new Set(list) : null;
    } catch {
      supported = null;
    }
  }
  async function requestPlan(v: string) {
    planning = v;
    planError = null;
    try {
      plan = await api.versionChangePlan(p.id, v);
      showUpdates = false;
    } catch (e) {
      planError = String(e);
    } finally {
      planning = null;
    }
  }
  /** "Activar" un apagado con versión nueva: pasa a los que se actualizan (y quedan prendidos). */
  function activate(c: VChange) {
    if (!plan) return;
    plan.updatedOff = plan.updatedOff.filter((x) => !(x.id === c.id && x.world === c.world));
    plan.update = [...plan.update, c];
  }
  async function applyPlan() {
    if (!plan || applying) return;
    const pl = $state.snapshot(plan);
    applying = true;
    // Se cierra el resumen: el avance se ve en la lectura del perfil (copiar, bajar, cambiar).
    plan = null;
    try {
      await api.versionChangeApply(pl);
      changed = { to: pl.toMc, off: pl.disable.length };
    } catch (e) {
      const msg = String(e);
      // El perfil cambió entre revisar y aplicar: se revisa de nuevo.
      if (msg.includes("volvé a revisar") || msg.includes("check again")) {
        store.banner = null;
        await requestPlan(pl.toMc);
      }
    } finally {
      applying = false;
    }
  }
  const dec1 = (n: number) => (n >= 1073741824 ? `${(n / 1073741824).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1048576))} MB`);

  let editIcon = $state(false);
  let ram = $state(4096);
  let args = $state("");
  let contentKind = $state<ContentKind>("mod");
  let argsError = $state<string | null>(null);
  let logBox = $state<HTMLDivElement>();
  let stick = true;

  // Derivado aparte: un refresh trae un objeto nuevo del mismo perfil y no tiene que contar como cambio.
  const pid = $derived(p.id);
  const task = $derived(store.task(p.id));
  const busy = $derived(task.state !== "stopped");
  const logs = $derived(store.logs[p.id] ?? []);
  const instrument = $derived(task.state === "running" ? "running" : busy ? "installing" : "idle");
  const progress = $derived(task.state === "launching" ? 1 : task.progress && task.progress.bytes_total ? task.progress.bytes_done / task.progress.bytes_total : 0);

  $effect(() => {
    // Al cambiar de perfil: traer su registro y su RAM.
    const id = pid;
    // Solo al cambiar de perfil: un refresh (cambiar el arranque, cerrar el juego) no tiene
    // que pisar lo que se está escribiendo ni borrar el error.
    untrack(() => {
      changed = null;
      plan = null;
      pickOpen = false;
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
      await api.deleteProfile(p.id, withBackups);
      confirmDelete = false;
      store.view = { name: "library" };
      await store.refresh();
    } catch (e) {
      confirmDelete = false;
      store.banner = { kind: "warn", text: String(e) };
      await store.refresh();
    }
  }


  // Copias de los mundos del perfil a borrar: la casilla sale solo si hay (destildada).
  let withBackups = $state(false);
  let delBackups = $state(0);
  $effect(() => {
    if (!confirmDelete) return;
    const id = p.id;
    withBackups = false;
    delBackups = 0;
    if (id) api.backupsList(id).then((l) => (delBackups = l.reduce((a, b) => a + b.size, 0))).catch(() => {});
  });
  const gbmb = (n: number) => (n >= 1073741824 ? `${(n / 1073741824).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1048576))} MB`);
</script>

<svelte:window onclick={onWindowClick} onkeydown={(e) => e.key === "Escape" && (srcMenu = false)} />

<section class="view">
  <div class="ihead">
    <Tesseract size={92} state={instrument} {progress} />
    <div class="meta">
      <div class="chips">
        <span class="src">{p.mcVersion}</span>
        <span class="src">{loaderLabel(p)}</span>
        {#if p.pack}<span class="packchip">{t("Modpack", "Modpack")}{p.pack.versionNumber ? ` · v${p.pack.versionNumber.replace(/^v/i, "")}` : ""}</span>{/if}
        <span class="sub">{ago(p.lastPlayed)}</span>
      </div>
      <div class="title">
        <button class="ico-btn" title={t("Cambiar icono y color", "Change icon and colour")} aria-label={t("Cambiar icono y color", "Change icon and colour")} onclick={() => (editIcon = true)}>
          <ProfileIcon {p} size={40} />
          <span class="ico-edit"><Icon name="image" size={15} /></span>
        </button>
        <h1>{p.name}</h1>
      </div>
      <Readout {p} />
    </div>
    <div class="actions">
      <button class="h-btn" title={t("Abrir carpeta del juego", "Open game folder")} aria-label={t("Abrir carpeta del juego", "Open game folder")} onclick={() => api.openGameDir(p.id)}><Icon name="folder" /></button>
      {#if !p.installed && !busy}
        <button class="h-btn" title={t("Descargar sin jugar", "Download without playing")} aria-label={t("Descargar sin jugar", "Download without playing")} onclick={() => store.install(p.id)}><Icon name="download" /></button>
      {/if}
      {#if task.state === "running"}
        <button class="h-btn danger on" title={t("Cerrar el juego", "Close the game")} aria-label={t("Cerrar el juego", "Close the game")} onclick={() => store.stop(p.id)}><Icon name="stop" /></button>
      {:else}
        <button class="h-primary" title={t("Jugar", "Play")} aria-label={t("Jugar", "Play")} disabled={busy} onclick={() => store.play(p.id)}><Icon name="play" size={20} /></button>
      {/if}
    </div>
  </div>

  <div class="tabs">
    <button class="h-tab" class:active={tab === "worlds"} onclick={() => (tab = "worlds")}>{t("Mundos", "Worlds")}</button>
    <button class="h-tab" class:active={tab === "content"} onclick={() => (tab = "content")}>{t("Contenido", "Content")}</button>
    <button class="h-tab" class:active={tab === "logs"} onclick={() => (tab = "logs")}>{t("Registro", "Log")}</button>
    <button class="h-tab" class:active={tab === "settings"} onclick={() => (tab = "settings")}>{t("Ajustes", "Settings")}</button>
    <div class="spacer"></div>
    {#if tab === "content"}
      <button class="btn-txt" onclick={() => (store.view = { name: "explore", profileId: p.id, kind: contentKind })}><Icon name="plus" size={13} stroke={2} />{t("Agregar contenido", "Add content")}</button>
    {/if}
  </div>

  <div class="scroll">
    {#if tab === "worlds"}
      <WorldsList {p} {busy} />
    {:else if tab === "content"}
      <ContentList {p} bind:kind={contentKind} locked={busy} />
    {:else if tab === "logs"}
      {#if logs.length === 0}
        <p class="sub">{t("Acá aparece lo que escribe Minecraft mientras corre. Todavía no hay nada.", "What Minecraft writes while it runs shows up here. Nothing yet.")}</p>
      {:else}
        <div class="logs selectable" bind:this={logBox} onscroll={onScroll}>
          {#each logs as l, i (i)}<div class={lineClass(l)}>{l}</div>{/each}
        </div>
      {/if}
    {:else}
      <div class="settings">
        <div class="h-settings-section">
          <h3>{t("Juego", "Game")}</h3>
          {#if p.pack}
            <div class="h-settings-row">
              <div><div class="rt">{t("Versión de Minecraft", "Minecraft version")} <span class="packchip">{t("Modpack", "Modpack")}{p.pack.versionNumber ? ` · ${p.pack.versionNumber}` : ""}</span></div><div class="sub">{t("La versión la define el pack. Actualizarlo va a estar acá.", "The pack decides the version. Updating it will be here.")}</div></div>
              <span class="src">{p.mcVersion} · {loaderLabel(p)}{p.loaderVersion ? ` ${p.loaderVersion}` : ""}</span>
            </div>
          {:else}
            <div class="h-settings-row">
              <div class="grow"><div class="rt">{t("Versión de Minecraft", "Minecraft version")}</div><div class="sub">{t("Subila o bajala: antes se revisa qué mods tienen versión y se copian los mundos.", "Move it up or down: Quark first checks which mods have a version and backs up the worlds.")}</div></div>
              <span class="src">{p.mcVersion} · {loaderLabel(p)}{p.loaderVersion ? ` ${p.loaderVersion}` : ""}</span>
              <button class="btn-txt" disabled={busy || !!planning} title={busy ? t("Cerrá el juego o esperá que termine", "Close the game or wait for it to finish") : ""} onclick={openPicker}>{planning ? t("Revisando…", "Checking…") : t("Cambiar", "Change")}</button>
            </div>
            {#if pickOpen}
              <div class="vpick">
                <VersionPicker bind:value={pickVersion} bind:open={pickOpen} {supported} loaderName={loaderLabel(p)} current={p.mcVersion} onpick={requestPlan} />
              </div>
            {/if}
            {#if planError}<p class="sub perr">{planError}</p>{/if}
            {#if changed}
              <p class="vdone"><Icon name="check" size={13} />{changed.off ? t(`Ahora en ${changed.to}. ${changed.off} ${changed.off === 1 ? "quedó desactivado" : "quedaron desactivados"}.`, `Now on ${changed.to}. ${changed.off} turned off.`) : t(`Ahora en ${changed.to}.`, `Now on ${changed.to}.`)}
                <button class="link" onclick={() => (tab = "content")}>{t("Ver en Contenido", "See in Content")}</button></p>
            {/if}
          {/if}
          <div class="h-settings-row">
            <div><div class="rt">{t("Usar la memoria general", "Use the general memory")}</div><div class="sub">{t("La de Ajustes → Java y memoria", "The one in Settings → Java and memory")}{gs ? ` (${gb(gs.ramMb)})` : ""}. <button class="link" onclick={openGeneral}>{t("Cambiarla", "Change it")}</button></div></div>
            <button class="h-toggle" role="switch" aria-checked={!!p.memGlobal} aria-label={t("Usar la memoria general", "Use the general memory")} disabled={busy} onclick={() => setMemGlobal(!p.memGlobal)}></button>
          </div>
          <div class="h-settings-row" class:inherited={p.memGlobal}>
            <div><div class="rt">{t("Memoria asignada", "Allocated memory")}</div><div class="sub">{p.memGlobal ? t("Viene de los ajustes generales.", "Comes from the general settings.") : t("Para Vanilla alcanzan 2–4 GB; con muchos mods, 6–8 GB.", "2–4 GB is enough for Vanilla; with many mods, 6–8 GB.")}</div></div>
            <div class="ram">
              {#if p.memGlobal && gs}
                <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} value={gs.ramMb} disabled
                  style="--fill:{((gs.ramMb - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" aria-label={t("Memoria general", "General memory")} />
                <span class="h-readout"><span>{gb(gs.ramMb)}</span></span>
              {:else}
                <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} bind:value={ram}
                  style="--fill:{((ram - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" onchange={saveRam} aria-label={t("Memoria asignada", "Allocated memory")} />
                <span class="h-readout"><span class="hot">{gb(ram)}</span></span>
              {/if}
            </div>
          </div>
        </div>
        <div class="h-settings-section">
          <h3>Java</h3>
          <div class="h-settings-row">
            <div><div class="rt">{t("Usar el Java general", "Use the general Java")}</div><div class="sub">{t(`Distribución, arranque y argumentos de Ajustes → Java y memoria. La versión es la que pide Minecraft ${p.mcVersion}.`, `Distribution, launch preset and arguments from Settings → Java and memory. The version is the one Minecraft ${p.mcVersion} asks for.`)} <button class="link" onclick={openGeneral}>{t("Cambiarlo", "Change it")}</button></div></div>
            <button class="h-toggle" role="switch" aria-checked={!!p.javaGlobal} aria-label={t("Usar el Java general", "Use the general Java")} disabled={busy} onclick={() => setJavaGlobal(!p.javaGlobal)}></button>
          </div>
          {#if p.javaGlobal && gs}
            <div class="h-settings-row inherited">
              <div><div class="rt">{t("Distribución", "Distribution")}</div><div class="sub">{t("Viene de los ajustes generales.", "Comes from the general settings.")}</div></div>
              <span class="src">{SOURCE_INFO[gs.javaSource].label}</span>
            </div>
            <div class="h-settings-row inherited">
              <div><div class="rt">{t("Arranque", "Launch preset")}</div><div class="sub">{t("Viene de los ajustes generales.", "Comes from the general settings.")}</div></div>
              <span class="src">{presets().find(([k]) => k === gs.javaPreset)?.[1]}{gs.javaArgs ? ` · ${gs.javaArgs}` : ""}</span>
            </div>
          {:else}
          <div class="h-settings-row top">
            <div><div class="rt">{t("Distribución", "Distribution")}</div><div class="sub">{t("Qué Java corre el juego.", "Which Java runs the game.")} {jopts ? t(`Minecraft ${p.mcVersion} pide Java ${jopts.required}.`, `Minecraft ${p.mcVersion} asks for Java ${jopts.required}.`) : ""}</div></div>
            <div class="jcol">
              <div class="h-select jsel">
                <button class="h-select-btn" class:open={srcMenu} disabled={busy} onclick={() => (srcMenu = !srcMenu)} aria-label={t("Distribución de Java", "Java distribution")}>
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
              <div><div class="rt">{t("Versión", "Version")}</div><div class="sub">{t("Automática = la que pide Minecraft. Más vieja no se puede.", "Auto = the one Minecraft asks for. Older is not allowed.")}</div></div>
              <div class="jcol">
                {#if !jopts}
                  <p class="sub jdesc">{jerr ?? "Cargando…"}</p>
                {:else}
                  <div class="h-segment majors">
                    <button class="h-segment-btn" class:active={major === null} disabled={busy} onclick={() => saveMajor(0)}>Auto · {jopts.required}</button>
                    {#each srcMajors as m (m.major)}
                      <button class="h-segment-btn" class:active={major === m.major} disabled={busy || m.major < jopts.required}
                        title={m.major < jopts.required ? t(`Minecraft ${p.mcVersion} necesita Java ${jopts.required} o más nuevo`, `Minecraft ${p.mcVersion} needs Java ${jopts.required} or newer`) : ""} onclick={() => saveMajor(m.major)}>{m.major}</button>
                    {/each}
                  </div>
                  <p class="sub jdesc">
                    {#if effMajor !== null && !srcMajors.some((m) => m.major === effMajor)}
                      <span class="jwarn">{t(`${SOURCE_INFO[source].label} no publica Java ${effMajor}: elegí otra versión o distribución.`, `${SOURCE_INFO[source].label} doesn't publish Java ${effMajor}: pick another version or distribution.`)}</span>
                    {:else if effDownloaded}
                      {t("Bajado", "Downloaded")}: Java {effDownloaded}.
                    {:else}
                      {t("Se baja la primera vez que juegues", "Downloads the first time you play")} ({source === "graalvm" ? "~300 MB" : "~50 MB"}).
                    {/if}
                    {#if jopts.required === 8 && effMajor !== null && effMajor > 8}<span class="jwarn"> {t("Las versiones anteriores a 1.17 suelen fallar con Java más nuevo que 8.", "Versions before 1.17 often fail with Java newer than 8.")}</span>{/if}
                  </p>
                {/if}
              </div>
            </div>
          {/if}
          {#if source === "path"}
            <div class="h-settings-row top">
              <div><div class="rt">{t("Java de la PC", "Java on this PC")}</div><div class="sub">{t("Los que encontró Quark, o pegá la ruta a un", "The ones Quark found, or paste the path to a")} <code>java.exe</code>.</div></div>
              <div class="jcol">
                {#if !jopts}
                  <p class="sub jdesc">{jerr ?? t("Buscando Javas instalados…", "Looking for installed Javas…")}</p>
                {:else}
                  {#if jopts.detected.length}
                    <div class="found">
                      {#each jopts.detected as f (f.path)}
                        {@const low = f.major < jopts.required}
                        <button class="fopt" class:active={p.javaPath === f.path} disabled={busy || low} title={low ? t(`Minecraft ${p.mcVersion} necesita Java ${jopts.required} o más nuevo`, `Minecraft ${p.mcVersion} needs Java ${jopts.required} or newer`) : f.path} onclick={() => savePath(f.path)}>
                          <span class="fmaj">{f.major}</span>
                          <span class="jl"><b>{f.vendor}</b><span class="sub fpath">{f.version} · {f.path}</span></span>
                          {#if p.javaPath === f.path}<Icon name="check" size={13} />{/if}
                        </button>
                      {/each}
                    </div>
                  {:else}
                    <p class="sub jdesc">{t("No se encontró ningún Java instalado.", "No installed Java was found.")}</p>
                  {/if}
                  <div class="prow">
                    <input class="h-input mono" placeholder="C:\…\bin\java.exe" spellcheck="false" bind:value={pathInput} disabled={busy}
                      onkeydown={(e) => e.key === "Enter" && savePath(pathInput)} aria-label={t("Ruta a java.exe", "Path to java.exe")} />
                    <button class="btn-txt" disabled={busy || !pathInput.trim()} onclick={() => savePath(pathInput)}>{t("Usar", "Use")}</button>
                  </div>
                  {#if pathError}<p class="sub jerr">{pathError}</p>{:else if !p.javaPath}<p class="sub jdesc"><span class="jwarn">{t("Elegí uno para poder jugar.", "Pick one to be able to play.")}</span></p>{/if}
                {/if}
              </div>
            </div>
          {/if}
          <div class="h-settings-row top">
            <div><div class="rt">{t("Arranque", "Launch preset")}</div><div class="sub">{t("Cómo maneja Java la memoria. Los tres andan en cualquier PC.", "How Java handles memory. All three work on any PC.")}</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each presets() as [key, label] (key)}
                  <button class="h-segment-btn" class:active={preset === key} disabled={busy} onclick={() => savePreset(key)}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">{PRESET_DESC[preset]}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Argumentos propios", "Custom arguments")}</div><div class="sub">{t("Se suman después del arranque y lo pisan. Si elegís otro recolector", "Added after the launch preset and override it. If you pick another garbage collector")} (<code>-XX:+UseZGC</code>), {t("Quark saca el suyo.", "Quark drops its own.")}</div></div>
            <div class="jcol">
              <input class="h-input mono" class:bad={argsError} placeholder="-XX:+UseStringDeduplication" spellcheck="false" disabled={busy}
                bind:value={args} onblur={saveArgs} onkeydown={(e) => e.key === "Enter" && saveArgs()} aria-label={t("Argumentos de Java propios", "Custom Java arguments")} />
              {#if argsError}<p class="sub jerr">{argsError}</p>{:else if busy}<p class="sub jdesc">{t("Se aplican la próxima vez que abras el juego.", "They apply the next time you open the game.")}</p>{/if}
            </div>
          </div>
          {/if}
        </div>
        <div class="h-settings-section">
          <h3>{t("Perfil", "Profile")}</h3>
          <div class="h-settings-row">
            <div><div class="rt">{t("Icono y color", "Icon and colour")}</div><div class="sub">{t("Una textura de Minecraft, una imagen tuya o la inicial del nombre.", "A Minecraft texture, an image of yours or the name's initial.")}</div></div>
            <button class="btn-txt" onclick={() => (editIcon = true)}><ProfileIcon {p} size={20} radius={5} />{t("Cambiar", "Change")}</button>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">{t("Borrar perfil", "Delete profile")}</div><div class="sub">{t("Se borran sus mundos y opciones. Las versiones y los assets descargados quedan para otros perfiles.", "Its worlds and options are deleted. Downloaded versions and assets stay for other profiles.")}</div></div>
            <button class="btn-txt danger" disabled={busy} onclick={() => (confirmDelete = true)}><Icon name="trash" size={13} />{t("Borrar", "Delete")}</button>
          </div>
        </div>
      </div>
    {/if}
  </div>
</section>

{#if editIcon}
  <IconEditor {p} onclose={() => (editIcon = false)} />
{/if}

{#if plan}
  {@const pl = plan}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && !applying && (plan = null)}>
    <div class="h-modal vplan" role="dialog" aria-modal="true" aria-labelledby="vptitle">
      <span class="h-tag">{t("CAMBIAR VERSIÓN", "CHANGE VERSION")}</span>
      <h2 id="vptitle">{t(`Pasar a Minecraft ${pl.toMc}`, `Move to Minecraft ${pl.toMc}`)}</h2>
      {#if pl.downgrade}
        <p class="vwarn"><Icon name="warn" size={14} />{t("Bajar de versión puede romper los mundos. Se copian antes de cambiar.", "Going down a version can break worlds. They’re backed up before the change.")}</p>
      {/if}
      <div class="vlines">
        {#if pl.loaderTo}<div><span class="k">{loaderLabel(p)}</span><span>{pl.loaderFrom ?? "-"} → {pl.loaderTo}</span></div>{/if}
        {#if pl.javaReset}<div><span class="k">Java</span><span>{t(`${pl.javaReset} → el que pide Minecraft (${pl.javaNeeded})`, `${pl.javaReset} → the one Minecraft asks for (${pl.javaNeeded})`)}</span></div>{/if}
        <div><span class="k">{t("Mundos", "Worlds")}</span><span>{pl.worlds ? t(`Se copian ${pl.worlds} (${dec1(pl.worldsBytes)})`, `${pl.worlds} backed up (${dec1(pl.worldsBytes)})`) : t("No hay mundos", "No worlds")}</span></div>
      </div>
      <div class="vsecs">
        {#if pl.update.length}
          <button class="vsec-h" class:open={showUpdates} onclick={() => (showUpdates = !showUpdates)}><Icon name="chev" size={12} />{t(`Se actualizan (${pl.update.length})`, `Updated (${pl.update.length})`)}</button>
          {#if showUpdates}{#each pl.update as c (c.id + (c.world ?? ""))}<div class="vrow"><span class="vt">{c.title}</span><span class="vv">{c.from} → {c.to}</span></div>{/each}{/if}
        {/if}
        {#if pl.reenable.length}
          <div class="vsec-h static">{t(`Se reactivan (${pl.reenable.length})`, `Turned back on (${pl.reenable.length})`)}</div>
          {#each pl.reenable as c (c.id + (c.world ?? ""))}<div class="vrow"><span class="vt">{c.title}</span><span class="vv">{c.to ? `${c.from} → ${c.to}` : c.from}</span></div>{/each}
        {/if}
        {#if pl.updatedOff.length}
          <div class="vsec-h static">{t(`Apagados con versión nueva (${pl.updatedOff.length})`, `Off, with a new version (${pl.updatedOff.length})`)}</div>
          {#each pl.updatedOff as c (c.id + (c.world ?? ""))}<div class="vrow"><span class="vt">{c.title}</span><span class="vv">{c.from} → {c.to}</span><button class="btn-txt mini" onclick={() => activate(c)}>{t("Activar", "Turn on")}</button></div>{/each}
        {/if}
        {#if pl.maybeBroken.length}
          <div class="vsec-h static">{t(`Puede que no anden (${pl.maybeBroken.length})`, `Might not work (${pl.maybeBroken.length})`)}</div>
          {#each pl.maybeBroken as c (c.id + (c.world ?? ""))}<div class="vrow"><span class="vt">{c.title}</span><span class="vv dim">{t("sin versión declarada, queda activo", "no declared version, stays on")}</span></div>{/each}
        {/if}
        {#if pl.disable.length}
          <div class="vsec-h static off">{t(`Quedan desactivados (${pl.disable.length})`, `Turned off (${pl.disable.length})`)}</div>
          {#each pl.disable as c (c.id + (c.world ?? ""))}<div class="vrow"><span class="vt">{c.title}</span><span class="vv off">{c.reason}</span></div>{/each}
        {/if}
        {#if !pl.update.length && !pl.reenable.length && !pl.updatedOff.length && !pl.maybeBroken.length && !pl.disable.length}
          <p class="sub">{pl.keep.length ? t("Todo el contenido ya anda con esa versión.", "All content already works with that version.") : t("El perfil no tiene contenido para revisar.", "The profile has no content to check.")}</p>
        {/if}
      </div>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus disabled={applying} onclick={() => (plan = null)}>{t("Cancelar", "Cancel")}</button>
        <button class="h-primary wide" disabled={applying} onclick={applyPlan}>{applying ? t("Cambiando…", "Changing…") : t("Continuar", "Continue")}</button>
      </div>
    </div>
  </div>
{/if}

{#if confirmDelete}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmDelete = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cdel">
      <span class="h-tag">{t("CONFIRMAR", "CONFIRM")}</span>
      <h2 id="cdel">{t(`¿Borrar «${p.name}»?`, `Delete “${p.name}”?`)}</h2>
      <p class="sub">{t("Se borra la carpeta del perfil con todos sus mundos. No se puede deshacer.", "The profile folder is deleted with all its worlds. This can't be undone.")}</p>
      {#if delBackups > 0}
        <div class="bk-opt"><button class="h-toggle" role="switch" aria-checked={withBackups} aria-labelledby="bkopt" onclick={() => (withBackups = !withBackups)}></button><span id="bkopt">{t(`Borrar también las copias de sus mundos (${gbmb(delBackups)})`, `Also delete its world backups (${gbmb(delBackups)})`)}</span></div>
      {/if}
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus onclick={() => (confirmDelete = false)}>{t("Cancelar", "Cancel")}</button>
        <button class="btn-txt danger-fill" onclick={doDelete}>{t("Borrar perfil", "Delete profile")}</button>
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
  .grow { flex: 1; }
  .vpick { max-width: 320px; margin: -4px 0 12px; }
  .perr { color: var(--signal-danger-text); margin: -4px 0 10px; }
  .vdone { display: flex; align-items: center; gap: 7px; font-size: 12.5px; color: var(--accent-text); margin: -2px 0 12px; }
  .packchip { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; padding: 1px 7px; margin-left: 6px; border-radius: var(--r-pill); color: var(--accent-text); background: rgba(var(--accent-rgb), .12); vertical-align: 1px; }
  .vplan { width: min(560px, 92vw); max-height: 86vh; display: flex; flex-direction: column; }
  .vwarn { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--signal-warn); margin: 0 0 10px; }
  .vlines { display: flex; flex-direction: column; gap: 4px; font-size: 12.5px; margin-bottom: 10px; }
  .vlines .k { display: inline-block; min-width: 90px; font-family: var(--font-hud); font-size: 10px; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .vsecs { overflow-y: auto; min-height: 0; flex: 1; display: flex; flex-direction: column; gap: 2px; padding-right: 4px; margin-bottom: 12px; }
  .vsec-h { display: flex; align-items: center; gap: 6px; margin-top: 8px; padding: 4px 0; font-family: var(--font-hud); font-size: 10px; letter-spacing: .08em; text-transform: uppercase; color: var(--text); background: none; border: 0; cursor: pointer; text-align: left; }
  .vsec-h.static { cursor: default; padding-left: 18px; }
  .vsec-h :global(svg) { transform: rotate(-90deg); transition: transform 140ms ease; }
  .vsec-h.open :global(svg) { transform: none; }
  .vsec-h.off { color: var(--signal-warn); }
  .vrow { display: flex; align-items: center; gap: 10px; font-size: 12.5px; padding: 3px 0 3px 18px; }
  .vt { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .vv { font-family: var(--font-hud); font-size: 10px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 55%; }
  .vv.off { color: var(--signal-warn); text-transform: none; font-family: inherit; font-size: 12px; }
  .vv.dim { font-family: inherit; font-size: 11.5px; }
  .btn-txt.mini { padding: 2px 9px; font-size: 11.5px; }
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
  .bk-opt { display: flex; align-items: center; gap: 10px; font-size: 12.5px; margin: 4px 0 2px; }
</style>
