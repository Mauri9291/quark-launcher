<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Ventana de modpacks: populares de Modrinth o CurseForge (o búsqueda), importar un .mrpack o
  // un zip de CurseForge, y la ficha.
  import Icon from "./Icon.svelte";
  import PackDetail from "./PackDetail.svelte";
  import { api, type CfCategory, type PackHit, type PackSummary, type Source } from "$lib/api";
  import { compact, LOADER_NAMES, store } from "$lib/store.svelte";
  import { onMount } from "svelte";

  let { onback, onclose }: { onback: () => void; onclose: () => void } = $props();

  let query = $state("");
  let source = $state<Source>("modrinth");
  /** Categorías de modpacks de CurseForge (en inglés, de su API). */
  let cfCats = $state<CfCategory[]>([]);
  let hits = $state<PackHit[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let open = $state<string | null>(null);
  let file = $state<{ summary: PackSummary; token: string; name: string } | null>(null);
  let fileInput = $state<HTMLInputElement>();
  let fileBusy = $state(false);
  // Aparte del de búsqueda: un .mrpack roto no tiene que vaciar la lista ni ofrecer "Reintentar".
  let fileError = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  // Filtros (como en Modrinth): categorías (todas a la vez), versión de Minecraft y cargador.
  const CATEGORIES: [string, () => string][] = [
    ["adventure", () => t("Aventura", "Adventure")],
    ["challenging", () => t("Desafío", "Challenging")],
    ["combat", () => t("Combate", "Combat")],
    ["kitchen-sink", () => t("De todo un poco", "Kitchen sink")],
    ["lightweight", () => t("Liviano", "Lightweight")],
    ["magic", () => t("Magia", "Magic")],
    ["multiplayer", () => t("Multijugador", "Multiplayer")],
    ["optimization", () => t("Optimización", "Optimization")],
    ["quests", () => t("Misiones", "Quests")],
    ["technology", () => t("Tecnología", "Technology")],
  ];
  const catList = $derived<[string, () => string][]>(source === "curseforge" ? cfCats.map((c) => [c.id, () => c.name]) : CATEGORIES);
  const catName = (id: string) => catList.find(([c]) => c === id)?.[1]() ?? id;
  function setSource(s: Source) {
    if (s === source) return;
    source = s;
    cats = [];
    if (s === "curseforge" && !cfCats.length) api.curseforgeCategories("modpack").then((c) => (cfCats = c), () => {});
    load(true);
  }
  let cats = $state<string[]>([]);
  let mcVersion = $state<string | null>(null);
  let loaderF = $state<string | null>(null);
  let menu = $state<"cat" | "ver" | "loader" | null>(null);
  let verFilter = $state("");
  const releases = $derived((store.manifest?.versions ?? []).filter((v) => v.kind === "release" && (!verFilter.trim() || v.id.includes(verFilter.trim()))));
  const filtered = $derived(cats.length > 0 || !!mcVersion || !!loaderF);
  function setFilter(fn: () => void) {
    fn();
    load(true);
  }
  function toggleCat(c: string) {
    setFilter(() => (cats = cats.includes(c) ? cats.filter((x) => x !== c) : [...cats, c]));
  }

  async function load(reset: boolean) {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const page = await api.modpackSearch(query, reset ? 0 : hits.length, { categories: cats, version: mcVersion, loader: loaderF }, source);
      if (my !== seq) return;
      // Al paginar, Modrinth puede repetir un pack si el orden cambió entre pedidos (descargas
      // en vivo); repetido rompe el #each con clave.
      const seen = new Set(reset ? [] : hits.map((h) => h.projectId));
      const fresh = page.hits.filter((h) => !seen.has(h.projectId) && seen.add(h.projectId));
      hits = reset ? fresh : [...hits, ...fresh];
      total = page.total;
    } catch (e) {
      if (my !== seq) return;
      error = String(e);
      if (reset) {
        hits = [];
        total = 0;
      }
    } finally {
      if (my === seq) loading = false;
    }
  }

  onMount(() => {
    load(true);
    store.loadManifest();
    return () => clearTimeout(timer);
  });
  function onInput() {
    clearTimeout(timer);
    timer = setTimeout(() => load(true), 350);
  }

  async function pickFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = "";
    if (!f) return;
    fileBusy = true;
    fileError = null;
    try {
      const buf = new Uint8Array(await f.arrayBuffer());
      let bin = "";
      for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
      const r = await api.modpackFileSummary(btoa(bin));
      file = { summary: r.summary, token: r.token, name: f.name };
    } catch (err) {
      fileError = `${f.name}: ${String(err)}`;
    } finally {
      fileBusy = false;
    }
  }

  const loaderName = (l: string) => ({ fabric: "Fabric", forge: "Forge", neoforge: "NeoForge", quilt: "Quilt" })[l] ?? l;
  const needs = (h: PackHit) => loaderName(h.loaders.find((l) => !["fabric", "quilt", "forge", "neoforge"].includes(l)) ?? h.loaders[0] ?? "");

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape" || open || file) return;
    if (menu) menu = null;
    else onclose();
  }
</script>

<svelte:window onkeydown={onKey} onclick={() => (menu = null)} />

{#if open || file}
  <PackDetail projectId={open} file={file} onback={() => { open = null; file = null; }} {onclose} />
{:else}
  <div class="m-head">
    <div class="head-l">
      <button class="h-ghost-icon" aria-label={t("Volver", "Back")} title={t("Volver", "Back")} onclick={onback}><Icon name="back" size={15} /></button>
      <div><span class="h-tag">{t("NUEVO PERFIL", "NEW PROFILE")}</span><h2 id="np-title">Modpack</h2></div>
    </div>
    <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
  </div>

  <div class="bar">
    <label class="h-search"><Icon name="search" size={14} /><input placeholder={source === "curseforge" ? t("Buscar modpacks en CurseForge", "Search modpacks on CurseForge") : t("Buscar modpacks en Modrinth", "Search modpacks on Modrinth")} bind:value={query} oninput={onInput} /></label>
    <div class="h-segment src">
      <button class="h-segment-btn" class:active={source === "modrinth"} onclick={() => setSource("modrinth")}>Modrinth</button>
      <button class="h-segment-btn" class:active={source === "curseforge"} disabled={!store.curseforge} title={store.curseforge ? "" : t("Esta versión de Quark no tiene acceso a CurseForge", "This Quark build has no CurseForge access")} onclick={() => setSource("curseforge")}>CurseForge</button>
      <button class="h-segment-btn" disabled={fileBusy} onclick={() => fileInput?.click()}>{fileBusy ? t("Leyendo…", "Reading…") : t("Desde archivo", "From file")}</button>
    </div>
    <input bind:this={fileInput} type="file" accept=".mrpack,.zip" hidden onchange={pickFile} />
  </div>
  {#if fileError}
    <div class="ferr">
      <Icon name="warn" size={14} /><span>{fileError}</span>
      <button class="h-ghost-icon" aria-label={t("Cerrar aviso", "Dismiss")} onclick={() => (fileError = null)}><Icon name="close" size={12} /></button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="filters" onclick={(e) => e.stopPropagation()}>
    <div class="h-select" class:open={menu === "cat"}>
      <button class="h-select-btn" class:open={menu === "cat"} class:set={cats.length > 0} onclick={() => (menu = menu === "cat" ? null : "cat")}>
        <span>{cats.length === 0 ? t("Categorías", "Categories") : cats.length === 1 ? catName(cats[0]) : t(`${cats.length} categorías`, `${cats.length} categories`)}</span>
        <span class="h-select-chev"><Icon name="chev" size={13} /></span>
      </button>
      {#if menu === "cat"}
        <div class="h-select-menu fmenu" role="listbox" aria-multiselectable="true">
          {#each catList as [id, name] (id)}
            <button class="h-select-opt" class:active={cats.includes(id)} role="option" aria-selected={cats.includes(id)} onclick={() => toggleCat(id)}>
              <span>{name()}</span>{#if cats.includes(id)}<Icon name="check" size={13} />{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="h-select" class:open={menu === "ver"}>
      <button class="h-select-btn" class:open={menu === "ver"} class:set={!!mcVersion} onclick={() => (menu = menu === "ver" ? null : "ver")}>
        <span>{mcVersion ?? t("Versión", "Version")}</span>
        <span class="h-select-chev"><Icon name="chev" size={13} /></span>
      </button>
      {#if menu === "ver"}
        <div class="h-select-menu fmenu vmenu" role="listbox">
          <label class="h-search"><Icon name="search" size={12} /><input placeholder={t("Buscar versión", "Search version")} bind:value={verFilter} /></label>
          <div class="vlist">
            <button class="h-select-opt" class:active={!mcVersion} role="option" aria-selected={!mcVersion} onclick={() => setFilter(() => { mcVersion = null; menu = null; })}>
              <span>{t("Todas", "All")}</span>{#if !mcVersion}<Icon name="check" size={13} />{/if}
            </button>
            {#each releases as v (v.id)}
              <button class="h-select-opt" class:active={v.id === mcVersion} role="option" aria-selected={v.id === mcVersion} onclick={() => setFilter(() => { mcVersion = v.id; menu = null; })}>
                <span>{v.id}</span>{#if v.id === mcVersion}<Icon name="check" size={13} />{/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
    <div class="h-select" class:open={menu === "loader"}>
      <button class="h-select-btn" class:open={menu === "loader"} class:set={!!loaderF} onclick={() => (menu = menu === "loader" ? null : "loader")}>
        <span>{loaderF ? LOADER_NAMES[loaderF] : t("Cargador", "Loader")}</span>
        <span class="h-select-chev"><Icon name="chev" size={13} /></span>
      </button>
      {#if menu === "loader"}
        <div class="h-select-menu fmenu" role="listbox">
          {#each [null, "fabric", "quilt", "forge", "neoforge"] as l (l ?? "all")}
            <button class="h-select-opt" class:active={l === loaderF} role="option" aria-selected={l === loaderF} onclick={() => setFilter(() => { loaderF = l; menu = null; })}>
              <span>{l ? LOADER_NAMES[l] : t("Todos", "All")}</span>{#if l === loaderF}<Icon name="check" size={13} />{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
    {#if filtered}
      <button class="btn-txt clear" onclick={() => setFilter(() => { cats = []; mcVersion = null; loaderF = null; })}><Icon name="close" size={12} />{t("Limpiar", "Clear")}</button>
    {/if}
  </div>

  <div class="list-head">
    <span class="lbl">{query.trim() || filtered ? t("Resultados", "Results") : t("Populares", "Popular")}</span>
    {#if total}<span class="h-readout dim">{compact(total)}</span>{/if}
  </div>

  <div class="list">
    {#if error}
      <div class="state">
        <p class="err">{error}</p>
        <button class="btn-txt" onclick={() => load(true)}><Icon name="refresh" size={13} />{t("Reintentar", "Retry")}</button>
      </div>
    {:else if !loading && hits.length === 0}
      <div class="state"><p class="sub">{query.trim() ? t(`No hay modpacks que coincidan con “${query}”.`, `No modpacks match “${query}”.`) : t("No hay modpacks con esos filtros.", "No modpacks with those filters.")}</p></div>
    {/if}
    {#each hits as h (h.projectId)}
      <button class="row" class:off={!h.supported} onclick={() => (open = h.projectId)}>
        {#if h.iconUrl}<img class="ico" src={h.iconUrl} alt="" loading="lazy" />{:else}<span class="pico" style="--s:46px;--h:{(h.title.charCodeAt(0) * 37) % 360}">{h.title[0]}</span>{/if}
        <span class="meta">
          <span class="t">{h.title}</span>
          <span class="d">{h.description}</span>
          <span class="chips">
            {#each h.loaders as l (l)}<span class="src">{loaderName(l)}</span>{/each}
            {#each h.mcVersions as v (v)}<span class="src">{v}</span>{/each}
            {#if !h.supported}<span class="src warn">{t(`Necesita ${needs(h)} · pronto`, `Needs ${needs(h)} · soon`)}</span>{/if}
          </span>
        </span>
        <span class="side">
          <span class="by">{h.author}</span>
          <span class="h-readout"><span class="hot">{compact(h.downloads)}</span><span class="dim">{t("DESCARGAS", "DOWNLOADS")}</span></span>
        </span>
      </button>
    {/each}
    {#if loading}
      <p class="sub state">{t("Cargando…", "Loading…")}</p>
    {:else if !error && hits.length < total}
      <button class="h-more" onclick={() => load(false)}>{t("Ver más", "Show more")}</button>
    {/if}
  </div>
{/if}

<style>
  .head-l { display: flex; align-items: center; gap: 10px; }
  .bar { display: flex; gap: 10px; align-items: center; }
  .bar .h-search { flex: 1; padding: 7px 12px; }
  .src.h-segment { flex: none; grid-auto-columns: auto; }
  .src .h-segment-btn { padding: 7px 14px; font-size: 12px; }
  .src .h-segment-btn:disabled { opacity: .4; cursor: default; }
  .list-head { display: flex; align-items: center; gap: 8px; }
  .filters { display: flex; gap: 8px; align-items: center; }
  .filters .h-select { position: relative; width: 170px; }
  .filters .h-select-btn { width: 100%; padding-top: 6px; padding-bottom: 6px; font-size: 12px; }
  .filters .h-select-btn.set { border-color: rgba(var(--accent-rgb), .45); color: var(--accent-text); }
  .fmenu { left: 0; top: calc(100% + 6px); min-width: 100%; padding: 6px; z-index: 30; max-height: 320px; overflow-y: auto; }
  .fmenu .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr 14px; gap: 8px; align-items: center; font-size: 12.5px; }
  .vmenu { display: flex; flex-direction: column; gap: 6px; overflow: hidden; }
  .vmenu .h-search { padding: 5px 10px; }
  .vmenu .h-search input { font-size: 12px; }
  .vlist { overflow-y: auto; min-height: 0; max-height: 250px; }
  .clear { font-size: 12px; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; margin: 0 -6px; padding: 0 6px; }
  .row {
    display: grid; grid-template-columns: 46px 1fr auto; gap: 14px; align-items: center; padding: 10px; border-radius: 12px; text-align: left;
    border: 1px solid transparent; transition: background 120ms ease, border-color 120ms ease;
  }
  .row:hover { background: rgba(255,255,255,.04); border-color: var(--line-soft); }
  .row.off .ico, .row.off .t { opacity: .6; }
  .ico { width: 46px; height: 46px; border-radius: 12px; object-fit: cover; background: var(--bg-deep); box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .meta { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .t { font-weight: 700; font-size: 13.5px; }
  .d { font-size: 12px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .chips { display: flex; gap: 5px; flex-wrap: wrap; }
  .src.warn { color: var(--signal-warn); border-color: rgba(245,184,75,.3); background: rgba(245,184,75,.08); }
  .side { display: flex; flex-direction: column; align-items: flex-end; gap: 6px; }
  .by { font-size: 11.5px; color: var(--muted); }
  .side .h-readout { gap: 6px; font-size: 9.5px; }
  .state { display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 26px 0; text-align: center; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .ferr { display: flex; align-items: center; gap: 10px; padding: 6px 6px 6px 12px; border-radius: 12px; font-size: 12px; color: var(--signal-danger-text); background: color-mix(in srgb, var(--signal-danger-text) 7%, transparent); border: 1px solid color-mix(in srgb, var(--signal-danger-text) 28%, transparent); }
  .ferr span { flex: 1; color: var(--text); }
  .h-more { align-self: center; margin: 8px 0; }
</style>
