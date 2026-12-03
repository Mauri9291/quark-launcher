<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Importar un perfil de otro launcher (Prism, Modrinth App, CurseForge): se copia su carpeta a un
  // perfil nuevo de Quark con la misma versión y cargador. El original no se toca.
  import Icon from "./Icon.svelte";
  import { api, type ImportFound, type ImportOptions, type ImportSizes } from "$lib/api";
  import { ago, LOADER_NAMES, store } from "$lib/store.svelte";
  import { onMount } from "svelte";

  let { onback, onclose }: { onback: () => void; onclose: () => void } = $props();

  let found = $state<ImportFound[] | null>(null);
  let error = $state<string | null>(null);
  let picked = $state<ImportFound | null>(null);
  let sizes = $state<ImportSizes | null>(null);
  let sizesError = $state<string | null>(null);
  let opts = $state<ImportOptions>({ worlds: true, backups: false, screenshots: true });
  let importing = $state(false);
  let importError = $state<string | null>(null);

  const SOURCES: Record<ImportFound["source"], string> = { prism: "Prism Launcher", multimc: "MultiMC", modrinth: "Modrinth App", curseforge: "CurseForge" };

  // Elegir la carpeta a mano: Prism portable, MultiMC, una instancia suelta… Queda recordada.
  let picking = $state(false);
  async function pickFolder() {
    picking = true;
    error = null;
    try {
      const f = await api.importPickFolder();
      if (f) found = f;
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      picking = false;
    }
  }

  function scan() {
    found = null;
    error = null;
    api.importScan().then((f) => (found = f), (e) => (error = String(e)));
  }
  onMount(scan);

  function pick(f: ImportFound) {
    if (!f.supported) return;
    if (picked?.gameDir === f.gameDir) {
      picked = null;
      return;
    }
    picked = f;
    sizes = null;
    sizesError = null;
    importError = null;
    const dir = f.gameDir;
    api.importSizes(dir).then(
      (s) => picked?.gameDir === dir && (sizes = s),
      (e) => picked?.gameDir === dir && (sizesError = String(e)),
    );
  }

  // Tamaños legibles: 344 MB, 14,6 GB.
  const size = (b: number) => (b >= 1e9 ? `${(b / 1073741824).toFixed(1).replace(".", ",")} GB` : `${Math.max(b > 0 ? 1 : 0, Math.round(b / 1048576))} MB`);
  const total = $derived(sizes ? sizes.base + (opts.worlds ? sizes.worlds : 0) + (opts.backups ? sizes.backups : 0) + (opts.screenshots ? sizes.screenshots : 0) : 0);

  async function doImport() {
    if (!picked || importing) return;
    importing = true;
    importError = null;
    try {
      const p = await api.importProfile(picked.gameDir, { ...opts });
      await store.refresh();
      onclose();
      store.open(p.id);
    } catch (e) {
      importError = String(e);
    } finally {
      importing = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="m-head">
  <div class="head-l">
    <button class="h-ghost-icon" aria-label={t("Volver", "Back")} title={t("Volver", "Back")} onclick={onback}><Icon name="back" size={15} /></button>
    <div><span class="h-tag">{t("NUEVO PERFIL", "NEW PROFILE")}</span><h2 id="np-title">{t("Importar", "Import")}</h2></div>
  </div>
  <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
</div>

<div class="leadrow">
  <p class="sub lead">{t("Perfiles de Prism Launcher, MultiMC, la Modrinth App y CurseForge de esta PC. Se copian a Quark con su versión, cargador, mods y mundos: el original queda como estaba.", "Profiles from Prism Launcher, MultiMC, the Modrinth App and CurseForge on this PC. They’re copied into Quark with their version, loader, mods and worlds: the original stays as it was.")}</p>
  <button class="btn-txt pick" disabled={picking} title={t("Si el launcher es portable o está en otra carpeta", "If the launcher is portable or in another folder")} onclick={pickFolder}><Icon name="folder" size={13} />{picking ? t("Eligiendo…", "Picking…") : t("Elegir carpeta…", "Choose folder…")}</button>
</div>

<div class="list">
  {#if error}
    <div class="state">
      <p class="err">{error}</p>
      <button class="btn-txt" onclick={scan}><Icon name="refresh" size={13} />{t("Reintentar", "Retry")}</button>
    </div>
  {:else if !found}
    <p class="sub state">{t("Buscando perfiles…", "Looking for profiles…")}</p>
  {:else if found.length === 0}
    <div class="state">
      <span class="h-ghost-icon static"><Icon name="download" size={20} /></span>
      <p class="sub">{t("No encontré perfiles de Prism Launcher, MultiMC, la Modrinth App ni CurseForge en esta PC. Si tu launcher es portable, elegí su carpeta.", "No Prism Launcher, MultiMC, Modrinth App or CurseForge profiles found on this PC. If your launcher is portable, choose its folder.")}</p>
      <div class="row-btns">
        <button class="btn-txt" disabled={picking} onclick={pickFolder}><Icon name="folder" size={13} />{t("Elegir carpeta…", "Choose folder…")}</button>
        <button class="btn-txt" onclick={scan}><Icon name="refresh" size={13} />{t("Buscar de nuevo", "Search again")}</button>
      </div>
    </div>
  {:else}
    {#each found as f (f.gameDir)}
      {@const on = picked?.gameDir === f.gameDir}
      <div class="item" class:on>
        <button class="row" class:off={!f.supported} disabled={!f.supported} onclick={() => pick(f)}
          title={f.supported ? "" : t(`Quark no soporta ${f.loader}`, `Quark doesn’t support ${f.loader}`)}>
          {#if f.iconData}<img class="ico" src={f.iconData} alt="" />{:else}<span class="pico" style="--s:46px;--h:{((f.name.charCodeAt(0) || 80) * 37) % 360}">{f.name[0] ?? "?"}</span>{/if}
          <span class="meta">
            <span class="t">{f.name}</span>
            <span class="chips">
              <span class="src">{f.mcVersion || "?"}</span>
              <span class="src">{LOADER_NAMES[f.loader] ?? f.loader}{f.loaderVersion ? ` ${f.loaderVersion}` : ""}</span>
              {#if !f.supported}<span class="src warn">{t("No soportado", "Not supported")}</span>{/if}
            </span>
            <span class="d">{f.mods} mods · {f.worlds} {f.worlds === 1 ? t("mundo", "world") : t("mundos", "worlds")}{f.lastPlayed ? ` · ${ago(f.lastPlayed).toLowerCase()}` : ""}</span>
          </span>
          <span class="side"><span class="by">{SOURCES[f.source]}</span></span>
        </button>
        {#if on}
          <div class="opts">
            {#if sizesError}
              <p class="err">{sizesError}</p>
            {:else if !sizes}
              <p class="sub">{t("Calculando cuánto pesa…", "Working out its size…")}</p>
            {:else}
              <div class="h-settings-row">
                <div><div class="rt">{t("Mods, configuración y el resto", "Mods, settings and the rest")}</div><div class="sub">{t("Siempre se copian.", "Always copied.")}{sizes.skipped > 0 ? ` ${t(`No se copian ${size(sizes.skipped)} de cachés (logs, Bobby, Voxy…): se regeneran solas.`, `${size(sizes.skipped)} of caches (logs, Bobby, Voxy…) aren’t copied: they rebuild themselves.`)}` : ""}</div></div>
                <span class="h-readout dim">{size(sizes.base)}</span>
              </div>
              {#each [["worlds", t("Mundos", "Worlds"), sizes.worlds], ["screenshots", t("Capturas", "Screenshots"), sizes.screenshots], ["backups", t("Copias de seguridad", "Backups"), sizes.backups]] as [key, label, bytes] (key)}
                {@const k = key as keyof ImportOptions}
                <div class="h-settings-row" class:inherited={!opts[k]}>
                  <div><div class="rt">{label}</div>{#if bytes === 0}<div class="sub">{t("No tiene.", "None.")}</div>{/if}</div>
                  <span class="toggle-side">
                    <span class="h-readout dim">{size(Number(bytes))}</span>
                    <button class="h-toggle" role="switch" aria-checked={opts[k]} aria-label={String(label)} disabled={bytes === 0} onclick={() => (opts[k] = !opts[k])}></button>
                  </span>
                </div>
              {/each}
              {#if importError}<p class="err">{importError}</p>{/if}
              <div class="go">
                <span class="h-readout">{t("SE COPIAN", "COPYING")} <span class="hot">{size(total)}</span></span>
                <button class="h-primary wide" disabled={importing} onclick={doImport}>{importing ? t("Importando…", "Importing…") : t("Importar", "Import")}</button>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    {/each}
  {/if}
</div>

<style>
  .head-l { display: flex; align-items: center; gap: 10px; }
  .leadrow { display: flex; align-items: flex-start; gap: 14px; margin-top: -6px; }
  .lead { margin: 0; flex: 1; font-size: 12.5px; line-height: 1.45; }
  .pick { flex: none; }
  .row-btns { display: flex; gap: 8px; }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; margin: 0 -6px; padding: 0 6px; }
  .item { border-radius: 12px; border: 1px solid transparent; transition: background 120ms ease, border-color 120ms ease; }
  .item.on { background: rgba(255,255,255,.03); border-color: rgba(var(--accent-rgb), .35); }
  .row { width: 100%; display: grid; grid-template-columns: 46px 1fr auto; gap: 14px; align-items: center; padding: 10px; border-radius: 12px; text-align: left; }
  .row:hover:not(:disabled) { background: rgba(255,255,255,.04); }
  .row.off { opacity: .55; cursor: default; }
  .ico { width: 46px; height: 46px; border-radius: 12px; object-fit: cover; background: var(--bg-deep); box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .meta { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .t { font-weight: 700; font-size: 13.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .d { font-size: 12px; color: var(--muted); }
  .chips { display: flex; gap: 5px; flex-wrap: wrap; }
  .src.warn { color: var(--signal-warn); border-color: rgba(245,184,75,.3); background: rgba(245,184,75,.08); }
  .side { display: flex; flex-direction: column; align-items: flex-end; }
  .by { font-size: 11.5px; color: var(--muted); }
  .opts { padding: 4px 14px 14px 70px; display: flex; flex-direction: column; }
  .toggle-side { display: flex; align-items: center; gap: 12px; }
  .go { display: flex; align-items: center; justify-content: flex-end; gap: 16px; padding-top: 12px; }
  .h-primary:disabled { opacity: .5; cursor: default; }
  .state { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 30px 0; text-align: center; }
  .static { pointer-events: none; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
</style>
