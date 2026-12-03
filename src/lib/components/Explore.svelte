<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Explorar Modrinth (o CurseForge) sin atarse a un perfil: filtros al costado (versión, cargador, categorías)
  // y, al instalar, el cartel "¿Dónde lo instalo?" (perfiles compatibles o uno nuevo). Si se
  // abrió desde un perfil, los filtros arrancan con su versión y cargador y ese perfil va primero.
  import Icon from "./Icon.svelte";
  import InstallTarget from "./InstallTarget.svelte";
  import { api, type CfCategory, type ContentKind, type Hit, type Source } from "$lib/api";
  import { compact, LOADER_NAMES, store, tintFor } from "$lib/store.svelte";

  let { initialProfile, initialKind }: { initialProfile?: string; initialKind?: ContentKind } = $props();

  const KINDS: { key: ContentKind; label: string }[] = [
    { key: "mod", label: "Mods" },
    { key: "resourcepack", label: "Resource packs" },
    { key: "shader", label: "Shaders" },
    { key: "datapack", label: "Data packs" },
  ];

  // Categorías de Modrinth (`/v2/tag/category`) por tipo y grupo, con nombre en español.
  type Group = { head: () => string; items: [string, () => string][] };
  // Los data packs usan las mismas categorías que los mods.
  const MOD_CATS: Group[] = [{ head: () => t("Categorías", "Categories"), items: [
      ["adventure", () => t("Aventura", "Adventure")], ["decoration", () => t("Decoración", "Decoration")], ["economy", () => t("Economía", "Economy")],
      ["equipment", () => t("Equipamiento", "Equipment")], ["food", () => t("Comida", "Food")], ["game-mechanics", () => t("Mecánicas", "Game mechanics")],
      ["library", () => t("Librería", "Library")], ["magic", () => t("Magia", "Magic")], ["management", () => t("Gestión", "Management")],
      ["minigame", () => t("Minijuegos", "Minigame")], ["mobs", () => t("Criaturas", "Mobs")], ["optimization", () => t("Optimización", "Optimization")],
      ["social", () => "Social"], ["storage", () => t("Almacenamiento", "Storage")], ["technology", () => t("Tecnología", "Technology")],
      ["transportation", () => t("Transporte", "Transportation")], ["utility", () => t("Utilidad", "Utility")], ["worldgen", () => t("Generación de mundo", "World generation")],
      ["cursed", () => t("Maldito", "Cursed")],
    ] }];
  const CATS: Record<ContentKind, Group[]> = {
    mod: MOD_CATS,
    datapack: MOD_CATS,
    resourcepack: [
      { head: () => t("Categorías", "Categories"), items: [
        ["vanilla-like", () => t("Estilo vanilla", "Vanilla-like")], ["realistic", () => t("Realista", "Realistic")], ["simplistic", () => t("Simple", "Simplistic")],
        ["themed", () => t("Temático", "Themed")], ["decoration", () => t("Decoración", "Decoration")], ["combat", () => t("Combate", "Combat")],
        ["tweaks", () => t("Retoques", "Tweaks")], ["utility", () => t("Utilidad", "Utility")], ["modded", () => t("Para mods", "Modded")], ["cursed", () => t("Maldito", "Cursed")],
      ] },
      { head: () => t("Características", "Features"), items: [
        ["audio", () => t("Sonido", "Audio")], ["blocks", () => t("Bloques", "Blocks")], ["entities", () => t("Entidades", "Entities")],
        ["environment", () => t("Entorno", "Environment")], ["equipment", () => t("Equipamiento", "Equipment")], ["fonts", () => t("Fuentes", "Fonts")],
        ["gui", () => t("Interfaz", "GUI")], ["items", () => t("Ítems", "Items")], ["models", () => t("Modelos", "Models")],
        ["locale", () => t("Idioma", "Locale")], ["core-shaders", () => "Core shaders"],
      ] },
      { head: () => t("Resolución", "Resolution"), items: [
        ["8x-", () => "8x o menos"], ["16x", () => "16x"], ["32x", () => "32x"], ["48x", () => "48x"], ["64x", () => "64x"],
        ["128x", () => "128x"], ["256x", () => "256x"], ["512x+", () => t("512x o más", "512x+")],
      ] },
    ],
    shader: [
      { head: () => t("Categorías", "Categories"), items: [
        ["vanilla-like", () => t("Estilo vanilla", "Vanilla-like")], ["semi-realistic", () => t("Semirrealista", "Semi-realistic")], ["realistic", () => t("Realista", "Realistic")],
        ["fantasy", () => t("Fantasía", "Fantasy")], ["cartoon", () => t("Caricatura", "Cartoon")], ["cursed", () => t("Maldito", "Cursed")],
      ] },
      { head: () => t("Características", "Features"), items: [
        ["shadows", () => t("Sombras", "Shadows")], ["reflections", () => t("Reflejos", "Reflections")], ["colored-lighting", () => t("Luces de color", "Colored lighting")],
        ["atmosphere", () => t("Atmósfera", "Atmosphere")], ["foliage", () => t("Follaje", "Foliage")], ["bloom", () => "Bloom"],
        ["pbr", () => "PBR"], ["path-tracing", () => "Path tracing"],
      ] },
      { head: () => t("Rendimiento", "Performance"), items: [
        ["potato", () => t("Para PC papa", "Potato")], ["low", () => t("Liviano", "Low")], ["medium", () => t("Medio", "Medium")],
        ["high", () => t("Pesado", "High")], ["screenshot", () => t("Para capturas", "Screenshots")],
      ] },
    ],
  };

  // svelte-ignore state_referenced_locally
  let kind = $state<ContentKind>(initialKind ?? "mod");
  // svelte-ignore state_referenced_locally
  const context = store.profiles.find((p) => p.id === initialProfile) ?? null;
  let source = $state<Source>("modrinth");
  /** Categorías de CurseForge por tipo (en inglés, vienen de su API). */
  let cfCats = $state<Partial<Record<ContentKind, CfCategory[]>>>({});
  let query = $state("");
  let version = $state<string | null>(context?.mcVersion ?? null);
  let loader = $state<string | null>(context && context.loader !== "vanilla" ? context.loader : null);
  let cats = $state<string[]>([]);
  let verOpen = $state(false);
  let srcOpen = $state(false);
  const SOURCES: { key: Source; label: string; sub: () => string }[] = [
    { key: "modrinth", label: "Modrinth", sub: () => t("Abierto, sin publicidad", "Open, no ads") },
    { key: "curseforge", label: "CurseForge", sub: () => t("El catálogo más grande", "The biggest catalog") },
  ];
  let verFilter = $state("");
  let hits = $state<Hit[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let installFor = $state<Hit | null>(null);
  /** Lo que ya está en el perfil de origen (solo si se abrió desde uno). */
  let installed = $state<Set<string>>(new Set());

  $effect(() => {
    store.loadManifest();
    if (context) tintFor(context);
  });
  const releases = $derived((store.manifest?.versions ?? []).filter((v) => v.kind === "release" && (!verFilter.trim() || v.id.includes(verFilter.trim()))));
  const filtered = $derived(cats.length > 0 || !!version || !!loader);

  async function loadInstalled() {
    if (!context) return;
    try {
      installed = new Set((await api.contentList(context.id)).map((i) => i.projectId));
    } catch {
      /* sin marca */
    }
  }

  // Búsqueda: espera 350 ms al escribir, descarta respuestas viejas y mantiene los resultados
  // anteriores mientras tanto.
  let seq = 0;
  $effect(() => {
    const k = kind, q = query, src = source, f = { categories: [...cats], version, loader };
    const mine = ++seq;
    loading = true;
    loadInstalled();
    const timer = setTimeout(async () => {
      try {
        const page = await api.modrinthBrowse(q, k, 0, f, src);
        if (mine !== seq) return;
        hits = page.hits;
        total = page.total;
        error = null;
      } catch (e) {
        if (mine === seq) error = String(e);
      } finally {
        if (mine === seq) loading = false;
      }
    }, q ? 350 : 0);
    return () => clearTimeout(timer);
  });

  async function more() {
    const mine = seq;
    loading = true;
    try {
      const page = await api.modrinthBrowse(query, kind, hits.length, { categories: cats, version, loader }, source);
      if (mine !== seq) return;
      const seen = new Set(hits.map((h) => h.projectId));
      hits = [...hits, ...page.hits.filter((h) => !seen.has(h.projectId))];
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  function setKind(k: ContentKind) {
    if (k === kind) return;
    kind = k;
    cats = []; // las categorías son distintas en cada tipo
  }
  function setSource(s: Source) {
    if (s === source) return;
    source = s;
    cats = []; // cada fuente tiene sus categorías
  }
  // Categorías de CurseForge del tipo abierto: las de primer nivel con sus hijas debajo.
  $effect(() => {
    const k = kind;
    if (source !== "curseforge" || cfCats[k]) return;
    api.curseforgeCategories(k).then((c) => (cfCats[k] = c), () => (cfCats[k] = []));
  });
  const cfTree = $derived.by(() => {
    const all = cfCats[kind] ?? [];
    const tops = all.filter((c) => !c.parent || !all.some((x) => x.id === c.parent));
    return tops.flatMap((top) => [{ c: top, child: false }, ...all.filter((c) => c.parent === top.id).map((c) => ({ c, child: true }))]);
  });
  function toggleCat(c: string) {
    cats = cats.includes(c) ? cats.filter((x) => x !== c) : [...cats, c];
  }
  function clearFilters() {
    cats = [];
    version = null;
    loader = null;
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") verOpen = srcOpen = false;
  }
</script>

<svelte:window onkeydown={onKey} onclick={() => (verOpen = srcOpen = false)} />

<section class="view">
  <div class="ex-top">
    <div class="ex-search">
      <label class="h-search"><Icon name="search" size={14} /><input placeholder={source === "curseforge" ? t("Buscar en CurseForge", "Search CurseForge") : t("Buscar en Modrinth", "Search Modrinth")} bind:value={query} /></label>
      {#if store.curseforge}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="h-select srcsel" class:open={srcOpen} onclick={(e) => e.stopPropagation()}>
          <button class="h-select-btn" class:open={srcOpen} aria-label={t("Dónde buscar", "Where to search")} onclick={() => { srcOpen = !srcOpen; verOpen = false; }}>
            <span>{SOURCES.find((x) => x.key === source)?.label}</span><span class="h-select-chev"><Icon name="chev" size={13} /></span>
          </button>
          {#if srcOpen}
            <div class="h-select-menu smenu" role="listbox">
              {#each SOURCES as x (x.key)}
                <button class="h-select-opt" class:active={x.key === source} role="option" aria-selected={x.key === source} onclick={() => { setSource(x.key); srcOpen = false; }}>
                  <span class="opt"><span>{x.label}</span><span class="osub">{x.sub()}</span></span>{#if x.key === source}<Icon name="check" size={13} />{:else}<span></span>{/if}
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
    <div class="ex-row">
      {#each KINDS as k (k.key)}
        <button class="h-tab" class:active={kind === k.key} onclick={() => setKind(k.key)}>{k.label}</button>
      {/each}
      <div class="spacer"></div>
      {#if context}<span class="ctx">{t("Para", "For")} <b>{context.name}</b> · {t("lo elegís al instalar", "you pick when installing")}</span>{/if}
      <span class="h-readout dim">{source === "curseforge" ? "CURSEFORGE" : "MODRINTH"}{#if total}{` · ${compact(total)} ${t("RESULTADOS", "RESULTS")}`}{/if}{#if loading}{` · ${t("BUSCANDO…", "SEARCHING…")}`}{/if}</span>
    </div>
  </div>

  <div class="ex-body">
    <!-- Filtros al costado, como en Modrinth -->
    <aside class="filters">
      <div class="fgroup">
        <span class="lbl">{t("Versión", "Version")}</span>
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="h-select" class:open={verOpen} onclick={(e) => e.stopPropagation()}>
          <button class="h-select-btn" class:open={verOpen} class:set={!!version} onclick={() => { verOpen = !verOpen; srcOpen = false; }}>
            <span>{version ?? t("Todas", "All")}</span><span class="h-select-chev"><Icon name="chev" size={13} /></span>
          </button>
          {#if verOpen}
            <div class="h-select-menu vmenu" role="listbox">
              <label class="h-search"><Icon name="search" size={12} /><input placeholder={t("Buscar versión", "Search version")} bind:value={verFilter} /></label>
              <div class="vlist">
                <button class="h-select-opt" class:active={!version} role="option" aria-selected={!version} onclick={() => { version = null; verOpen = false; }}>
                  <span>{t("Todas", "All")}</span>{#if !version}<Icon name="check" size={13} />{/if}
                </button>
                {#each releases as v (v.id)}
                  <button class="h-select-opt" class:active={v.id === version} role="option" aria-selected={v.id === version} onclick={() => { version = v.id; verOpen = false; }}>
                    <span>{v.id}</span>{#if v.id === version}<Icon name="check" size={13} />{/if}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      </div>

      {#if kind === "mod"}
        <div class="fgroup">
          <span class="lbl">{t("Cargador", "Loader")}</span>
          {#each [null, "fabric", "quilt", "forge", "neoforge"] as l (l ?? "all")}
            <button class="fopt" class:on={loader === l} onclick={() => (loader = l)}>
              <span class="radio"></span>{l ? LOADER_NAMES[l] : t("Todos", "All")}
            </button>
          {/each}
        </div>
      {/if}

      {#if source === "curseforge"}
        <div class="fgroup">
          <span class="lbl">{t("Categorías", "Categories")}</span>
          {#each cfTree as { c, child } (c.id)}
            <button class="fopt" class:on={cats.includes(c.id)} class:child onclick={() => toggleCat(c.id)}>
              <span class="box">{#if cats.includes(c.id)}<Icon name="check" size={10} />{/if}</span>{c.name}
            </button>
          {:else}
            <span class="sub small">{t("Cargando…", "Loading…")}</span>
          {/each}
        </div>
      {:else}
      {#each CATS[kind] as g (g.head())}
        <div class="fgroup">
          <span class="lbl">{g.head()}</span>
          {#each g.items as [id, name] (id)}
            <button class="fopt" class:on={cats.includes(id)} onclick={() => toggleCat(id)}>
              <span class="box">{#if cats.includes(id)}<Icon name="check" size={10} />{/if}</span>{name()}
            </button>
          {/each}
        </div>
      {/each}
      {/if}

      {#if filtered}
        <button class="btn-txt clear" onclick={clearFilters}><Icon name="close" size={12} />{t("Limpiar filtros", "Clear filters")}</button>
      {/if}
    </aside>

    <div class="results">
      {#if error}
        <p class="err">{error}</p>
      {:else if hits.length === 0 && !loading}
        <p class="sub">{t(`Sin resultados${query ? ` para “${query}”` : ""}${filtered ? " con esos filtros" : ""}.`, `No results${query ? ` for “${query}”` : ""}${filtered ? " with those filters" : ""}.`)}</p>
      {:else}
        {#each hits as h (h.projectId)}
          <div class="res">
            {#if h.iconUrl}
              <img class="ico-img" src={h.iconUrl} alt="" loading="lazy" />
            {:else}
              <div class="pico" style="--s:52px;--h:{(h.title.charCodeAt(0) * 37) % 360}">{h.title[0]}</div>
            {/if}
            <div class="mid">
              <div class="res-t"><b>{h.title}</b><span>{t("por", "by")} {h.author}</span></div>
              <p>{h.description}</p>
              <div class="tags">{#each h.categories.slice(0, 4) as c (c)}<span class="tag">{c}</span>{/each}</div>
            </div>
            <div class="res-side">
              <span class="h-readout">{compact(h.downloads)} {t("DESCARGAS", "DOWNLOADS")}</span>
              {#if context && installed.has(h.projectId)}
                <button class="h-chip inst" title={t("Instalarlo en otro perfil", "Install it in another profile")} onclick={() => (installFor = h)}>{t(`En ${context.name}`, `In ${context.name}`)}</button>
              {:else}
                <button class="btn-txt" onclick={() => (installFor = h)}><Icon name="download" size={13} stroke={2} />{t("Instalar", "Install")}</button>
              {/if}
            </div>
          </div>
        {/each}
        {#if hits.length < total}
          <button class="h-more" disabled={loading} onclick={more}>{t("Ver más", "Show more")} ({compact(total - hits.length)})</button>
        {/if}
      {/if}
    </div>
  </div>
</section>

{#if installFor}
  <InstallTarget hit={installFor} {kind} contextId={context?.id ?? null} preferLoader={loader} onclose={() => { installFor = null; loadInstalled(); }} />
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .ex-top { display: flex; flex-direction: column; gap: 12px; padding: 20px 26px 12px; border-bottom: 1px solid var(--line-soft); }
  .ex-search { display: flex; gap: 10px; align-items: stretch; }
  .ex-search .h-search { flex: 1; padding: 7px 13px; }
  .ex-search .h-search input { font-size: 12.5px; }
  .srcsel { position: relative; width: 170px; flex: none; }
  .srcsel .h-select-btn { width: 100%; height: 100%; font-size: 12.5px; }
  .smenu { left: auto; right: 0; top: calc(100% + 6px); width: 230px; padding: 6px; z-index: 30; }
  .smenu .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr 14px; gap: 8px; align-items: center; }
  .opt { display: flex; flex-direction: column; gap: 1px; text-align: left; }
  .opt > span:first-child { font-size: 12.5px; }
  .osub { font-size: 11px; color: var(--muted); }
  .ex-row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .ctx { font-size: 11.5px; color: var(--muted); }
  .ctx b { color: var(--text); font-weight: 600; }
  .spacer { flex: 1; }

  .ex-body { flex: 1; min-height: 0; display: grid; grid-template-columns: 210px 1fr; }
  .filters { min-height: 0; overflow-y: auto; padding: 14px 10px 30px 26px; display: flex; flex-direction: column; gap: 16px; border-right: 1px solid var(--line-soft); scrollbar-width: thin; }
  .fgroup { display: flex; flex-direction: column; gap: 1px; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); margin-bottom: 5px; }
  .fopt { display: flex; align-items: center; gap: 9px; padding: 4px 8px 4px 4px; border-radius: 7px; font-size: 12.5px; color: var(--muted); text-align: left; }
  .fopt:hover { color: var(--text); background: rgba(255,255,255,.04); }
  .fopt.on { color: var(--text); }
  .fopt.child { padding-left: 20px; font-size: 12px; }
  .small { font-size: 11.5px; padding: 4px; }
  .box { width: 14px; height: 14px; border-radius: 4px; border: 1px solid var(--line); display: grid; place-items: center; flex: none; }
  .fopt.on .box { background: var(--accent); border-color: var(--accent); color: #fff; }
  .radio { width: 12px; height: 12px; border-radius: 50%; border: 1px solid var(--line); flex: none; }
  .fopt.on .radio { border: 4px solid var(--accent); }
  .h-select { position: relative; }
  .h-select-btn { width: 100%; padding-top: 6px; padding-bottom: 6px; font-size: 12.5px; }
  .h-select-btn.set { border-color: rgba(var(--accent-rgb), .45); color: var(--accent-text); }
  .vmenu { left: 0; right: 0; top: calc(100% + 6px); padding: 6px; z-index: 30; display: flex; flex-direction: column; gap: 6px; }
  .vmenu .h-search { padding: 5px 10px; }
  .vmenu .h-search input { font-size: 12px; }
  .vlist { overflow-y: auto; max-height: 260px; }
  .vlist .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr 14px; gap: 8px; align-items: center; font-size: 12.5px; }
  .clear { align-self: flex-start; font-size: 12px; }

  .results { min-height: 0; overflow-y: auto; padding: 14px 26px 30px 18px; display: flex; flex-direction: column; gap: 6px; }
  .res { display: grid; grid-template-columns: 52px 1fr auto; gap: 14px; align-items: center; padding: 10px 12px; border-radius: 12px; border: 1px solid transparent; }
  .res:hover { background: rgba(255,255,255,.03); border-color: var(--line-soft); }
  .ico-img { width: 52px; height: 52px; border-radius: 13px; object-fit: cover; background: rgba(255,255,255,.04); box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .mid { min-width: 0; }
  .res-t { display: flex; align-items: baseline; gap: 8px; flex-wrap: wrap; }
  .res-t b { font-size: 14px; }
  .res-t span { font-size: 11.5px; color: var(--muted); }
  .res p { font-size: 12px; color: var(--muted); margin: 3px 0 6px; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .res-side { display: flex; flex-direction: column; align-items: flex-end; gap: 8px; }
  .inst { cursor: pointer; max-width: 160px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tags { display: flex; gap: 5px; flex-wrap: wrap; }
  .tag { font-size: 10.5px; color: var(--muted); padding: 1px 7px; border-radius: var(--r-pill); background: rgba(255,255,255,.04); text-transform: capitalize; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .h-more { align-self: center; margin-top: 8px; }
</style>
