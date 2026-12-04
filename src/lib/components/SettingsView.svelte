<script lang="ts">
  import { i18n, t } from "$lib/i18n.svelte";
  // Ajustes generales de Quark (la ruedita del riel). Secciones a la izquierda, planas (§12).
  import Icon from "./Icon.svelte";
  import { api, type JavaSource, type JavaPreset, type StorageUsage } from "$lib/api";
  import { hueHex, mb, store, tintFor } from "$lib/store.svelte";
  import { presets, PRESET_DESC, RAM_MAX, RAM_MIN, SOURCE_INFO, SOURCE_ORDER, gb } from "$lib/java";
  import { untrack } from "svelte";

  type Section = "java" | "play" | "storage" | "appearance" | "language" | "security" | "about";
  const SECTIONS: [Section, string][] = $derived([
    ["java", t("Java y memoria", "Java and memory")],
    ["play", t("Al jugar", "On launch")],
    ["storage", t("Almacenamiento", "Storage")],
    ["appearance", t("Apariencia", "Appearance")],
    ["language", t("Idioma", "Language")],
    ["security", t("Seguridad", "Security")],
    ["about", t("Acerca de", "About")],
  ]);
  const SECTION_KEYS: Section[] = ["java", "play", "storage", "appearance", "language", "security", "about"];
  const initial = store.view.name === "settings" ? store.view.section : undefined;
  let section = $state<Section>(SECTION_KEYS.find((k) => k === initial) ?? "java");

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
  const total = $derived(usage ? usage.instances + usage.libraries + usage.assets + usage.runtimes + usage.backups + usage.caches : 0);
  const dec = (s: string) => (i18n.lang === "en" ? s : s.replace(".", ","));
  const size = (b: number) => (b >= 1073741824 ? `${dec((b / 1073741824).toFixed(1))} GB` : `${dec(mb(b))} MB`);
  let clearingOrphans = $state(false);
  async function clearOrphans() {
    clearingOrphans = true;
    try {
      await api.backupsClearOrphans();
      loadUsage();
    } catch (e) {
      usageError = String(e);
    } finally {
      clearingOrphans = false;
    }
  }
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

  const ON_LAUNCH: ["stay" | "minimize" | "close", string, string][] = $derived([
    ["stay", t("Quedarse abierto", "Stay open"), t("Quark sigue abierto mientras jugás.", "Quark stays open while you play.")],
    ["minimize", t("Minimizarse", "Minimize"), t("Quark se minimiza al abrir el juego y vuelve cuando lo cerrás.", "Quark minimizes when the game opens and comes back when you close it.")],
    ["close", t("Cerrarse", "Close"), t("Quark se cierra al abrir el juego.", "Quark closes when the game opens.")],
  ]);

  const NODES = $derived([t("Microsoft (navegador)", "Microsoft (browser)"), "Xbox Live", "XSTS", "Minecraft Services", t("Licencia", "License")]);
  const reached = $derived(!store.account ? 0 : store.account.status === "pending_mojang" ? 3 : 5);

  function onWindowClick(e: MouseEvent) {
    if (srcMenu && !(e.target as Element).closest(".jsel")) srcMenu = false;
  }
</script>

<svelte:window onclick={onWindowClick} />

<section class="view">
  <div class="grid">
    <aside class="h-settings-nav">
      <div><span class="h-tag">{t("AJUSTES", "SETTINGS")}</span><h2>Quark</h2></div>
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
        <p class="sub">{t("Cargando…", "Loading…")}</p>
      {:else if section === "java"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Java y memoria", "Java and memory")}</h3></div>
          <p class="sub lead">{t(`Lo que usan los perfiles con "Usar lo general" encendido (${inheriting} ${inheriting === 1 ? "perfil" : "perfiles"}). La versión de Java es siempre la que pide cada versión de Minecraft; para fijar otra, hacelo en el perfil.`, `What profiles with "Use the general" turned on use (${inheriting} ${inheriting === 1 ? "profile" : "profiles"}). The Java version is always the one each Minecraft version asks for; to pin another, do it in the profile.`)}</p>
          <div class="h-settings-row">
            <div><div class="rt">{t("Memoria", "Memory")}</div><div class="sub">{t("Para Vanilla alcanzan 2–4 GB; con muchos mods, 6–8 GB.", "2–4 GB is enough for Vanilla; with many mods, 6–8 GB.")}</div></div>
            <div class="ram">
              <input class="h-slider" type="range" min={RAM_MIN} max={RAM_MAX} step={512} bind:value={ram}
                style="--fill:{((ram - RAM_MIN) / (RAM_MAX - RAM_MIN)) * 100}%" onchange={() => ram !== s.ramMb && save({ ramMb: ram })} aria-label={t("Memoria general", "General memory")} />
              <span class="h-readout"><span class="hot">{gb(ram)}</span></span>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Distribución", "Distribution")}</div><div class="sub">{t("Qué Java corre el juego.", "Which Java runs the game.")}</div></div>
            <div class="jcol">
              <div class="h-select jsel">
                <button class="h-select-btn" class:open={srcMenu} onclick={() => (srcMenu = !srcMenu)} aria-label={t("Distribución de Java", "Java distribution")}>
                  <span>{SOURCE_INFO[s.javaSource].label}</span><span class="h-select-chev"><Icon name="chev" size={12} /></span>
                </button>
                {#if srcMenu}
                  <div class="h-select-menu" role="listbox">
                    {#each SOURCE_ORDER as src (src)}
                      <button class="h-select-opt jopt" class:active={s.javaSource === src} role="option" aria-selected={s.javaSource === src} onclick={() => pickSource(src)}>
                        <span class="jl"><b>{SOURCE_INFO[src].label}</b><span class="sub">{src === "path" ? t("El instalado en la PC que mejor sirva para cada versión de Minecraft.", "The installed one on this PC that best fits each Minecraft version.") : SOURCE_INFO[src].desc}</span></span>
                        {#if s.javaSource === src}<Icon name="check" size={13} />{/if}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
              <p class="sub jdesc">{s.javaSource === "path" ? t("Cada perfil usa el Java de la PC más cercano a lo que pide su versión de Minecraft.", "Each profile uses the Java on this PC closest to what its Minecraft version asks for.") : SOURCE_INFO[s.javaSource].desc}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Arranque", "Launch preset")}</div><div class="sub">{t("Cómo maneja Java la memoria.", "How Java handles memory.")}</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each presets() as [key, label] (key)}
                  <button class="h-segment-btn" class:active={s.javaPreset === key} onclick={() => key !== s.javaPreset && save({ javaPreset: key as JavaPreset })}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">{PRESET_DESC[s.javaPreset]}</p>
            </div>
          </div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Argumentos propios", "Custom arguments")}</div><div class="sub">{t("Se suman después del arranque y lo pisan.", "Added after the launch preset and override it.")}</div></div>
            <div class="jcol">
              <input class="h-input mono" class:bad={argsError} placeholder="-XX:+UseStringDeduplication" spellcheck="false"
                bind:value={args} onblur={saveArgs} onkeydown={(e) => e.key === "Enter" && saveArgs()} aria-label={t("Argumentos de Java generales", "General Java arguments")} />
              {#if argsError}<p class="sub jerr">{argsError}</p>{/if}
            </div>
          </div>
        </div>
      {:else if section === "play"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Al jugar", "On launch")}</h3></div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Al abrir el juego", "When the game opens")}</div><div class="sub">{t("Qué hace Quark mientras jugás.", "What Quark does while you play.")}</div></div>
            <div class="jcol">
              <div class="h-segment">
                {#each ON_LAUNCH as [key, label] (key)}
                  <button class="h-segment-btn" class:active={s.onLaunch === key} onclick={() => key !== s.onLaunch && save({ onLaunch: key })}>{label}</button>
                {/each}
              </div>
              <p class="sub jdesc">
                {ON_LAUNCH.find(([k]) => k === s.onLaunch)?.[2]}
                {#if s.onLaunch === "close"}<span class="jwarn"> {t("Si Quark se cierra, no se cuenta el tiempo jugado ni las sesiones, y no queda el registro.", "If Quark closes, play time and sessions are not counted and there is no log.")}</span>{/if}
              </p>
            </div>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">{t("Abrir el registro si el juego falla", "Open the log if the game fails")}</div><div class="sub">{t("Cuando Minecraft se cierra con un error, Quark muestra el registro de ese perfil.", "When Minecraft closes with an error, Quark shows that profile’s log.")}</div></div>
            <button class="h-toggle" role="switch" aria-checked={s.openLogOnCrash} aria-label={t("Abrir el registro si el juego falla", "Open the log if the game fails")} onclick={() => save({ openLogOnCrash: !s.openLogOnCrash })}></button>
          </div>
        </div>
      {:else if section === "storage"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Almacenamiento", "Storage")}</h3></div>
          <div class="h-settings-row">
            <div class="grow"><div class="rt">{t("Carpeta de datos", "Data folder")}</div><div class="sub path selectable">{store.info?.dataDir ?? ""}</div></div>
            <button class="btn-txt" onclick={() => api.openDataDir()}><Icon name="folder" size={13} />{t("Abrir carpeta", "Open folder")}</button>
          </div>
          {#if usageError}
            <p class="sub jerr">{usageError}</p>
          {:else if !usage}
            <p class="sub">{t("Midiendo…", "Measuring…")}</p>
          {:else}
            <div class="use">
              <div class="bar">
                {#each [["instances", usage.instances], ["libraries", usage.libraries], ["assets", usage.assets], ["runtimes", usage.runtimes], ["backups", usage.backups], ["caches", usage.caches]] as [k, v] (k)}
                  <span class="seg {k}" style="flex:{Math.max(Number(v), 1)}"></span>
                {/each}
              </div>
              <div class="legend">
                <span><i class="instances"></i>{t("Perfiles (mundos, mods, capturas)", "Profiles (worlds, mods, screenshots)")}<b>{size(usage.instances)}</b></span>
                <span><i class="libraries"></i>{t("Versiones y librerías", "Versions and libraries")}<b>{size(usage.libraries)}</b></span>
                <span><i class="assets"></i>{t("Assets del juego", "Game assets")}<b>{size(usage.assets)}</b></span>
                <span><i class="runtimes"></i>Java<b>{size(usage.runtimes)}</b></span>
                <span><i class="backups"></i>{t("Copias de mundos", "World backups")}<b>{size(usage.backups)}</b></span>
                <span><i class="caches"></i>{t("Cachés", "Caches")}<b>{size(usage.caches)}</b></span>
                <span class="tot">Total<b>{size(total)}</b></span>
              </div>
            </div>
          {/if}
          {#if usage && usage.backupsOrphaned > 0}
            <div class="h-settings-row">
              <div><div class="rt">{t("Copias de perfiles borrados", "Backups of deleted profiles")}</div><div class="sub">{t(`Copias de mundos de perfiles que ya no existen: ${size(usage.backupsOrphaned)}.`, `World backups of profiles that no longer exist: ${size(usage.backupsOrphaned)}.`)}</div></div>
              <button class="btn-txt" disabled={clearingOrphans} onclick={clearOrphans}><Icon name="trash" size={13} />{t("Borrarlas", "Delete them")}</button>
            </div>
          {/if}
          <div class="h-settings-row">
            <div><div class="rt">{t("Limpiar caché", "Clear cache")}</div><div class="sub">{t("Miniaturas, íconos de mods, instaladores y Javas que ningún perfil usa. Se vuelven a bajar si hacen falta.", "Thumbnails, mod icons, installers and Javas no profile uses. They download again if needed.")}{#if freed !== null} <span class="ok">{t(`Se liberaron ${size(freed)}.`, `${size(freed)} freed.`)}</span>{/if}</div></div>
            <button class="btn-txt" disabled={!usage || clearing} onclick={() => (confirmClear = true)}><Icon name="trash" size={13} />{t("Limpiar", "Clear")}</button>
          </div>
        </div>
      {:else if section === "appearance"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Apariencia", "Appearance")}</h3></div>
          <div class="h-settings-row top">
            <div><div class="rt">{t("Color de la app", "App colour")}</div><div class="sub">{s.accentHue == null ? t("Sigue al perfil elegido.", "Follows the selected profile.") : t("Un color fijo para toda la app.", "One fixed colour for the whole app.")}</div></div>
            <div class="jcol">
              <div class="h-segment">
                <button class="h-segment-btn" class:active={s.accentHue == null} onclick={() => s.accentHue != null && setHue(null)}>{t("El del perfil", "The profile’s")}</button>
                <button class="h-segment-btn" class:active={s.accentHue != null} onclick={() => s.accentHue == null && setHue(shownHue)}>{t("Fijo", "Fixed")}</button>
              </div>
              {#if s.accentHue != null}
                <div class="h-swatches">
                  {#each HUES as h (h)}
                    <button class="h-swatch" class:selected={hueDist(h, shownHue) < 7.5} style="--sw:{hueHex(h)}" aria-label={t(`Tono ${h}`, `Hue ${h}`)} onclick={() => setHue(h)}></button>
                  {/each}
                </div>
                <div class="hue-row">
                  <input class="hue" type="range" min="0" max="359" step="1" value={shownHue} style="--rainbow:{RAINBOW};--sw:{hueHex(shownHue)}"
                    aria-label={t("Tono libre", "Free hue")} oninput={dragHue} onchange={() => hueDraft !== null && setHue(hueDraft)} />
                  <span class="h-readout"><span class="hot">{shownHue}°</span></span>
                </div>
              {/if}
              <button class="link" onclick={() => setHue(null)} disabled={s.accentHue == null}>{t("Volver al color de Quark", "Back to Quark’s colour")}</button>
            </div>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">{t("Reducir animaciones", "Reduce motion")}</div><div class="sub">{t("El teseracto queda quieto y la fila de perfiles no se mueve sola. Si Windows pide menos movimiento, ya se respeta.", "The tesseract stays still and the profile row doesn’t move by itself. If Windows asks for less motion, it’s already respected.")}</div></div>
            <button class="h-toggle" role="switch" aria-checked={s.reduceMotion} aria-label={t("Reducir animaciones", "Reduce motion")} onclick={() => save({ reduceMotion: !s.reduceMotion })}></button>
          </div>
        </div>
      {:else if section === "language"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Idioma", "Language")}</h3></div>
          <div class="h-settings-row">
            <div><div class="rt">{t("Idioma de Quark", "Quark’s language")}</div><div class="sub">{t("Se cambia al momento. Lo que escriben Minecraft y los mods en el registro queda como viene.", "Changes right away. What Minecraft and mods write in the log stays as it is.")}</div></div>
            <div class="h-segment">
              <button class="h-segment-btn" class:active={s.language !== "en"} onclick={() => s.language === "en" && save({ language: "es" })}>Español</button>
              <button class="h-segment-btn" class:active={s.language === "en"} onclick={() => s.language !== "en" && save({ language: "en" })}>English</button>
            </div>
          </div>
        </div>
      {:else if section === "security"}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Cómo se protege tu cuenta", "How your account is protected")}</h3></div>
          <div class="flow">
            {#each NODES as n, i (n)}
              {#if i > 0}<span class="arr" class:hot={i < reached}></span>{/if}
              <span class="node" class:hot={i < reached}>{n}</span>
            {/each}
          </div>
          <div class="sec-list">
            <div class="sec"><Icon name="shield" size={18} /><div><b>{t("Tu contraseña nunca pasa por Quark", "Your password never goes through Quark")}</b><span>{t("El inicio de sesión se hace en la página oficial de Microsoft, en tu navegador (OAuth con PKCE). La app solo recibe un permiso, no tu clave.", "You sign in on Microsoft’s official page, in your browser (OAuth with PKCE). The app only gets a permission, not your password.")}</span></div></div>
            <div class="sec"><Icon name="shield" size={18} /><div><b>{t("Sesión guardada en el Administrador de credenciales de Windows", "Session saved in the Windows Credential Manager")}</b><span>{t("Una por cuenta, protegida con tu usuario de Windows. En la carpeta de Quark solo quedan los nombres de las cuentas, sin tokens.", "One per account, protected by your Windows user. Quark’s folder only keeps account names, no tokens.")}</span></div></div>
            <div class="sec"><Icon name="shield" size={18} /><div><b>{t("Sesión que se renueva sola", "A session that renews itself")}</b><span>{t("El permiso para jugar dura 24 horas y se pide uno nuevo al lanzar. Si Microsoft lo revoca, te lo avisamos.", "The permission to play lasts 24 hours and a new one is requested at launch. If Microsoft revokes it, we let you know.")}</span></div></div>
            <div class="sec"><Icon name="check" size={18} /><div><b>{t("Descargas verificadas", "Verified downloads")}</b><span>{t("Cada archivo del juego se compara con su hash SHA-1 antes de usarse.", "Every game file is checked against its SHA-1 hash before use.")}</span></div></div>
          </div>
        </div>
      {:else}
        <div class="h-settings-section">
          <div class="h-settings-head"><h3>{t("Acerca de", "About")}</h3></div>
          <div class="h-settings-row">
            <div><div class="rt">Quark {store.info?.version ?? ""}</div><div class="sub">{t("Launcher de Minecraft: Java Edition. Línea Hadron.", "Minecraft: Java Edition launcher. Hadron line.")}</div></div>
            <button class="btn-txt" onclick={() => api.openUrl("https://github.com/Mauri9291/quark-launcher")}><Icon name="external" size={13} />{t("Repositorio", "Repository")}</button>
          </div>
          <div class="h-settings-row">
            <div><div class="rt">{t("Actualizaciones", "Updates")}</div><div class="sub">{t("Pronto: Quark va a poder buscar y bajar sus versiones nuevas.", "Soon: Quark will be able to find and download its new versions.")}</div></div>
            <button class="btn-txt" disabled>{t("Buscar actualizaciones", "Check for updates")}</button>
          </div>
        </div>
      {/if}
    </div>
  </div>
</section>

{#if confirmClear && usage}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && !clearing && (confirmClear = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cclr">
      <span class="h-tag">{t("CONFIRMAR", "CONFIRM")}</span>
      <h2 id="cclr">{t("¿Limpiar la caché?", "Clear the cache?")}</h2>
      <p class="sub">{t(`Se borran hasta ${size(usage.caches)} de cachés, más los Javas que ningún perfil usa. Tus mundos, mods y perfiles no se tocan.`, `Up to ${size(usage.caches)} of caches is deleted, plus the Javas no profile uses. Your worlds, mods and profiles are not touched.`)}</p>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus disabled={clearing} onclick={() => (confirmClear = false)}>{t("Cancelar", "Cancel")}</button>
        <button class="btn-txt danger-fill" disabled={clearing} onclick={clearCache}>{clearing ? t("Limpiando…", "Clearing…") : t("Limpiar", "Clear")}</button>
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
  .backups { background: rgba(var(--accent-rgb), .45); }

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
  .m-actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
