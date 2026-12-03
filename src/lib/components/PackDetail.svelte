<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Ficha de un modpack: descripción y galería de Modrinth o CurseForge, versión del pack, mods que trae y
  // qué se va a instalar. También sirve para un .mrpack local (sin descripción ni galería).
  import Icon from "./Icon.svelte";
  import ShotViewer from "./ShotViewer.svelte";
  import { api, type PackDetail, type PackSummary } from "$lib/api";
  import { compact, store, tintFor } from "$lib/store.svelte";
  import { untrack } from "svelte";

  let {
    projectId,
    file,
    onback,
    onclose,
  }: {
    projectId: string | null;
    file: { summary: PackSummary; token: string; name: string } | null;
    onback: () => void;
    onclose: () => void;
  } = $props();

  let detail = $state<PackDetail | null>(null);
  let error = $state<string | null>(null);
  let versionId = $state<string | null>(null);
  // La ficha se vuelve a montar por cada pack, así que alcanza con el valor inicial.
  let summary = $state<PackSummary | null>(untrack(() => file?.summary ?? null));
  let summaryError = $state<string | null>(null);
  let tab = $state<"desc" | "gallery" | "mods">(untrack(() => (file ? "mods" : "desc")));
  let menuOpen = $state(false);
  let viewer = $state<number | null>(null);
  let installing = $state(false);

  // Un pack puede publicar versiones para varios cargadores (Fabric y NeoForge, por ejemplo):
  // se elige el cargador y el menú muestra solo sus versiones. Antes se mezclaban todas y se
  // elegía sola la más nueva, que casi siempre era la de Fabric.
  const LOADER_ORDER = ["fabric", "neoforge", "forge", "quilt"];
  const KNOWN = ["vanilla", ...LOADER_ORDER];
  let loader = $state<string | null>(null);
  function loadersOf(d: PackDetail): string[] {
    const set = new Set(d.versions.flatMap((v) => v.loaders));
    return [...LOADER_ORDER.filter((l) => set.has(l)), ...[...set].filter((l) => !LOADER_ORDER.includes(l))];
  }
  function pickLoader(l: string | null, d: PackDetail | null = detail) {
    loader = l;
    const vs = d ? d.versions.filter((v) => !l || v.loaders.includes(l)) : [];
    versionId = (vs.find((v) => v.stable) ?? vs[0])?.id ?? null;
    menuOpen = loaderMenu = false;
  }
  let loaderMenu = $state(false);
  const countFor = (l: string) => {
    const n = detail?.versions.filter((v) => v.loaders.includes(l)).length ?? 0;
    return n === 1 ? t("1 versión", "1 version") : t(`${n} versiones`, `${n} versions`);
  };
  const loaders = $derived(detail ? loadersOf(detail) : []);
  const shownVersions = $derived(detail ? detail.versions.filter((v) => !loader || v.loaders.includes(loader)) : []);
  const soon = (l: string) => !KNOWN.includes(l);

  function loadDetail() {
    if (!projectId) return;
    const id = projectId;
    error = null;
    api.modpackDetail(id).then(
      (d) => {
        if (projectId !== id) return;
        detail = d;
        // El primero según LOADER_ORDER: Fabric si el pack lo tiene, si no NeoForge, Forge, Quilt.
        pickLoader(loadersOf(d)[0] ?? null, d);
      },
      (e) => projectId === id && (error = String(e)),
    );
  }
  $effect(loadDetail);

  // El resumen ("Al instalar", mods) sale del .mrpack de la versión elegida.
  function loadSummary() {
    const vid = versionId;
    if (!vid || file) return;
    summary = null;
    summaryError = null;
    api.modpackSummary(detail?.projectId ?? null, vid).then(
      (s) => vid === versionId && (summary = s),
      (e) => vid === versionId && (summaryError = String(e)),
    );
  }
  $effect(loadSummary);

  const version = $derived(detail?.versions.find((v) => v.id === versionId) ?? null);
  const loaderName = (l: string) => ({ vanilla: "Vanilla", fabric: "Fabric", forge: "Forge", neoforge: "NeoForge", quilt: "Quilt" })[l] ?? l;
  // Antes de tener el resumen, se decide por los cargadores que declara la versión.
  const blockedBy = $derived.by(() => {
    if (summary) return summary.supported ? null : loaderName(summary.loader);
    const ls = version?.loaders ?? [];
    if (!ls.length || ls.some((l) => KNOWN.includes(l))) return null;
    return loaderName(ls[0]);
  });
  const title = $derived(detail?.title ?? file?.summary.name ?? file?.name ?? "");

  function ago(iso: string): string {
    const d = (Date.now() - new Date(iso).getTime()) / 86400000;
    if (!isFinite(d)) return "";
    if (d < 1) return t("actualizado hoy", "updated today");
    if (d < 2) return t("actualizado ayer", "updated yesterday");
    if (d < 60) return t(`actualizado hace ${Math.round(d)} días`, `updated ${Math.round(d)} days ago`);
    return t(`actualizado hace ${Math.round(d / 30)} meses`, `updated ${Math.round(d / 30)} months ago`);
  }
  function size(bytes: number): string {
    return bytes >= 1e9 ? `${(bytes / 1073741824).toFixed(1).replace(".", ",")} GB` : `${Math.max(1, Math.round(bytes / 1048576))} MB`;
  }

  // Links de la descripción: siempre afuera, en el navegador. Los relativos ("/mod/sodium",
  // "#instalar") son de la página del pack en Modrinth. El clic del medio también: sin esto,
  // WebView2 abría una ventana suya.
  function onDescClick(e: MouseEvent) {
    const a = (e.target as Element).closest("a");
    if (!a || (e.type === "auxclick" && e.button !== 1)) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (!href) return;
    let url: URL;
    try {
      url = new URL(href, detail?.projectId.startsWith("cf:") ? `https://www.curseforge.com/minecraft/modpacks/${detail.slug}` : `https://modrinth.com/modpack/${detail?.slug ?? ""}`);
    } catch {
      return;
    }
    if (url.protocol === "https:" || url.protocol === "http:") api.openUrl(url.href);
  }

  async function install() {
    if (installing || blockedBy) return;
    installing = true;
    try {
      const p = await api.modpackInstall(
        file ? { kind: "file", token: file.token } : { kind: "modrinth", projectId: detail!.projectId, versionId: versionId! },
      );
      await store.refresh();
      store.selectedId = p.id;
      store.view = { name: "library" };
      tintFor(p);
      onclose();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
      installing = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || viewer !== null) return;
    if (menuOpen || loaderMenu) menuOpen = loaderMenu = false;
    else onback();
  }
  function onWindowClick(e: MouseEvent) {
    const el = e.target as Element;
    if (menuOpen && !el.closest(".vsel")) menuOpen = false;
    if (loaderMenu && !el.closest(".lsel")) loaderMenu = false;
  }
</script>

<svelte:window onkeydown={onKey} onclick={onWindowClick} />

<div class="top">
  <button class="h-ghost-icon" aria-label={t("Volver a la lista", "Back to the list")} title={t("Volver", "Back")} onclick={onback}><Icon name="back" size={15} /></button>
  {#if detail?.iconUrl}<img class="ico" src={detail.iconUrl} alt="" />{:else}<span class="pico" style="--s:60px;--h:{((title.charCodeAt(0) || 80) * 37) % 360}">{title[0] ?? "?"}</span>{/if}
  <div class="meta">
    <h2 id="np-title">{title || (error ? t("No se pudo cargar", "Couldn’t load") : t("Cargando…", "Loading…"))}</h2>
    {#if detail}
      <span class="sub">{t("de", "by")} {detail.author || "?"} · {compact(detail.downloads)} {t("descargas", "downloads")} · {ago(detail.updated)}</span>
    {:else if file}
      <span class="sub">{t("Desde archivo", "From file")} · {file.name}</span>
    {/if}
    <span class="chips">
      {#if summary}
        <span class="src">{loaderName(summary.loader)}</span><span class="src">{summary.minecraft}</span>
      {:else if version}
        {#each version.loaders as l (l)}<span class="src">{loaderName(l)}</span>{/each}
        {#each version.mcVersions.slice(0, 2) as v (v)}<span class="src">{v}</span>{/each}
      {/if}
      {#each (detail?.categories ?? []).slice(0, 3) as c (c)}<span class="src dim">{c}</span>{/each}
    </span>
  </div>
  <div class="act">
    {#if loaders.length > 1}
      <!-- Desplegable (no pestañas): con Forge y Quilt la lista va a crecer. -->
      <div class="h-select lsel">
        <button class="h-select-btn" class:open={loaderMenu} onclick={() => { loaderMenu = !loaderMenu; menuOpen = false; }} aria-haspopup="listbox" aria-expanded={loaderMenu} aria-label={t("Cargador", "Loader")}>
          <span>{loader ? loaderName(loader) : t("Cargador", "Loader")}</span>
          <span class="h-select-chev"><Icon name="chev" size={14} /></span>
        </button>
        {#if loaderMenu}
          <div class="h-select-menu lmenu" role="listbox">
            {#each loaders as l (l)}
              <button class="h-select-opt" class:active={loader === l} role="option" aria-selected={loader === l} onclick={() => pickLoader(l)}
                title={soon(l) ? t(`Quark todavía no soporta ${loaderName(l)}`, `Quark doesn’t support ${loaderName(l)} yet`) : ""}>
                <span class="vn">{loaderName(l)}</span>
                {#if soon(l)}<span class="src warn">{t("Pronto", "Soon")}</span>{:else}<span></span>{/if}
                <span class="muted small">{countFor(l)}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    {#if detail && shownVersions.length}
      <div class="h-select vsel">
        <button class="h-select-btn" class:open={menuOpen} onclick={() => { menuOpen = !menuOpen; loaderMenu = false; }} aria-haspopup="listbox" aria-expanded={menuOpen}>
          <span>Versión {version?.number}{#if version}<span class="muted small"> · MC {version.mcVersions[0]}</span>{/if}</span>
          <span class="h-select-chev"><Icon name="chev" size={14} /></span>
        </button>
        {#if menuOpen}
          <div class="h-select-menu vmenu" role="listbox">
            {#each shownVersions as v (v.id)}
              <button class="h-select-opt" class:active={v.id === versionId} role="option" aria-selected={v.id === versionId} onclick={() => { versionId = v.id; menuOpen = false; }}>
                <span class="vn">{v.number}</span>
                {#if !v.stable}<span class="src warn">Beta</span>{/if}
                <span class="muted small">MC {v.mcVersions[0]}</span>
                <span class="vdate">{v.date}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    <div class="inst">
      {#if blockedBy}<span class="src warn">{t(`Necesita ${blockedBy} · pronto`, `Needs ${blockedBy} · soon`)}</span>{/if}
      <button class="h-primary wide" disabled={!!blockedBy || installing || (!file && !versionId)} onclick={install}>{installing ? t("Preparando…", "Preparing…") : t("Instalar", "Install")}</button>
    </div>
    <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
  </div>
</div>

<div class="tabs">
  {#if detail}
    <button class="h-tab" class:active={tab === "desc"} onclick={() => (tab = "desc")}>{t("Descripción", "Description")}</button>
    <button class="h-tab" class:active={tab === "gallery"} onclick={() => (tab = "gallery")} disabled={!detail.gallery.length}>{t("Galería", "Gallery")}<span class="n">{detail.gallery.length}</span></button>
  {/if}
  <button class="h-tab" class:active={tab === "mods"} onclick={() => (tab = "mods")}>Mods{#if summary}<span class="n">{summary.mods.length}</span>{/if}</button>
</div>

<div class="body">
  <div class="main">
    {#if error}
      <div class="retry"><p class="err">{error}</p><button class="btn-txt" onclick={loadDetail}><Icon name="refresh" size={13} />{t("Reintentar", "Retry")}</button></div>
    {:else if tab === "desc"}
      {#if detail}
        <!-- HTML saneado en Rust (ammonia) -->
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="md selectable" onclick={onDescClick} onauxclick={onDescClick}>{@html detail.bodyHtml}</div>
      {:else}
        <p class="sub">{t("Cargando la ficha…", "Loading details…")}</p>
      {/if}
    {:else if tab === "gallery" && detail}
      <div class="gal">
        {#each detail.gallery as g, i (g.url)}
          <button class="shot" title={g.title ?? ""} onclick={() => (viewer = i)}><img src={g.url} alt={g.title ?? ""} loading="lazy" /></button>
        {/each}
      </div>
    {:else}
      {#if summary}
        <div class="mods">
          {#each summary.mods as m (m)}<span>{m.replace(/\.jar$/, "")}</span>{/each}
        </div>
      {:else if summaryError}
        <div class="retry"><p class="err">{summaryError}</p><button class="btn-txt" onclick={loadSummary}><Icon name="refresh" size={13} />{t("Reintentar", "Retry")}</button></div>
      {:else}
        <p class="sub">{t("Leyendo el modpack…", "Reading the modpack…")}</p>
      {/if}
    {/if}
  </div>

  <aside class="facts">
    <span class="lbl">{t("Al instalar", "On install")}</span>
    {#if summary}
      <div class="fact"><span>Minecraft</span><b>{summary.minecraft}</b></div>
      <div class="fact"><span>{t("Cargador", "Loader")}</span><b>{loaderName(summary.loader)}{summary.loaderVersion ? ` ${summary.loaderVersion}` : ""}</b></div>
      <div class="fact"><span>Mods</span><b>{summary.mods.length}</b></div>
      <div class="fact"><span>{t("Descarga", "Download")}</span><b>~ {size(summary.downloadBytes)}</b></div>
      <div class="fact"><span>RAM</span><b>{summary.ramMb / 1024} GB</b></div>
      {#if summary.blocked?.length}
        <div class="blocked">
          <Icon name="warn" size={13} />
          <span>{summary.blocked.length === 1 ? t("1 mod hay que bajarlo a mano", "1 mod must be downloaded by hand") : t(`${summary.blocked.length} mods hay que bajarlos a mano`, `${summary.blocked.length} mods must be downloaded by hand`)}: {t("sus autores no dejan bajarlos desde launchers. Después de instalar, Contenido te da los links.", "their authors don’t allow launcher downloads. After installing, Content gives you the links.")}</span>
        </div>
      {/if}
    {:else if summaryError}
      <p class="err small">{t("No se pudo leer el modpack.", "Couldn’t read the modpack.")}</p>
      <button class="btn-txt" onclick={loadSummary}><Icon name="refresh" size={13} />{t("Reintentar", "Retry")}</button>
    {:else}
      <p class="sub small">{t("Leyendo el modpack…", "Reading the modpack…")}</p>
    {/if}
  </aside>
</div>

{#if viewer !== null && detail}
  <ShotViewer images={detail.gallery.map((g) => ({ url: g.rawUrl, label: g.title ?? "" }))} bind:index={viewer} onclose={() => (viewer = null)} />
{/if}

<style>
  .blocked { display: flex; gap: 8px; align-items: flex-start; margin-top: 10px; padding: 8px 10px; border-radius: 10px; font-size: 11.5px; line-height: 1.4; color: var(--signal-warn); background: color-mix(in srgb, var(--signal-warn) 7%, transparent); border: 1px solid color-mix(in srgb, var(--signal-warn) 28%, transparent); }
  .blocked span { color: var(--text); }
  .top { display: grid; grid-template-columns: auto 60px 1fr auto; gap: 14px; align-items: center; }
  .ico { width: 60px; height: 60px; border-radius: 15px; object-fit: cover; background: var(--bg-deep); box-shadow: inset 0 1px 0 rgba(255,255,255,.2), 0 6px 14px rgba(0,0,0,.45); }
  .meta { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .meta h2 { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta .sub { font-size: 12px; }
  .chips { display: flex; gap: 5px; flex-wrap: wrap; margin-top: 2px; }
  .src.dim { opacity: .7; }
  .src.warn { color: var(--signal-warn); border-color: rgba(245,184,75,.3); background: rgba(245,184,75,.08); }
  .act { display: flex; align-items: center; gap: 10px; }
  .vsel { position: relative; width: 230px; }
  .lsel { position: relative; width: 130px; }
  .lsel .h-select-btn { width: 100%; font-size: 12px; }
  .lmenu { left: 0; top: calc(100% + 6px); width: 230px; padding: 6px; }
  .lmenu .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr auto auto; gap: 8px; align-items: center; }
  .vsel .h-select-btn { width: 100%; font-size: 12px; }
  .vmenu { right: 0; left: auto; width: 300px; top: calc(100% + 6px); max-height: 300px; overflow-y: auto; padding: 6px; }
  .vmenu .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr auto auto auto; gap: 8px; align-items: center; }
  .vn { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .vdate { font-family: var(--font-hud); font-size: 9.5px; color: var(--muted); }
  .small { font-size: 11px; }
  .inst { display: flex; flex-direction: column; align-items: flex-end; gap: 5px; }
  .inst .h-primary:disabled { opacity: .45; cursor: default; }

  .tabs { display: flex; gap: 6px; padding-bottom: 10px; border-bottom: 1px solid var(--line-soft); }
  .tabs .h-tab:disabled { opacity: .4; cursor: default; }
  .n { font-family: var(--font-hud); font-size: 9.5px; opacity: .7; margin-left: 6px; }

  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 230px; gap: 18px; }
  .main { min-height: 0; overflow-y: auto; padding-right: 6px; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .retry { display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  .facts .btn-txt { align-self: flex-start; }

  /* Descripción de Modrinth */
  .md { font-size: 13px; line-height: 1.6; color: #c8cfdc; user-select: text; }
  .md :global(h1), .md :global(h2), .md :global(h3) { color: var(--text); margin: 18px 0 8px; line-height: 1.3; }
  .md :global(h1) { font-size: 19px; } .md :global(h2) { font-size: 16px; } .md :global(h3) { font-size: 14px; }
  .md :global(p) { margin: 0 0 10px; }
  .md :global(ul), .md :global(ol) { margin: 0 0 10px; padding-left: 20px; }
  .md :global(img) { max-width: 100%; height: auto; border-radius: 10px; }
  .md :global(a) { color: var(--accent-text); text-decoration: none; }
  .md :global(a:hover) { text-decoration: underline; }
  .md :global(code) { font-family: var(--font-hud); font-size: 11.5px; padding: 1px 5px; border-radius: 5px; background: var(--bg-deep); }
  .md :global(table) { border-collapse: collapse; margin: 0 0 10px; }
  .md :global(td), .md :global(th) { border: 1px solid var(--line); padding: 4px 8px; }
  .md :global(hr) { border: 0; border-top: 1px solid var(--line-soft); margin: 14px 0; }
  .md :global(:first-child) { margin-top: 0; }

  .gal { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 10px; }
  .shot { padding: 0; border-radius: 12px; overflow: hidden; aspect-ratio: 16 / 9; background: var(--bg-deep); box-shadow: var(--shadow-sunken); transition: transform var(--t-press) ease, box-shadow var(--t-press) ease; }
  .shot:hover { transform: translateY(-1px); box-shadow: 0 8px 20px rgba(0,0,0,.45), 0 0 0 1px rgba(var(--accent-rgb), .45); }
  .shot img { width: 100%; height: 100%; object-fit: cover; display: block; }

  .mods { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 2px 16px; font-size: 12px; color: #c8cfdc; }
  .mods span { padding: 5px 0; border-bottom: 1px solid var(--line-soft); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .facts { align-self: start; display: flex; flex-direction: column; gap: 9px; padding: 14px; border-radius: 12px; background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); }
  .fact { display: flex; justify-content: space-between; gap: 10px; font-size: 12px; }
  .fact span { color: var(--muted); }
  .fact b { font-weight: 700; text-align: right; }
</style>
