<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { api, IRIS_ID, irisState, type ContentKind, type Hit, type Profile } from "$lib/api";
  import { compact, loaderLabel, store, tintFor } from "$lib/store.svelte";

  let { initialProfile, initialKind }: { initialProfile?: string; initialKind?: ContentKind } = $props();

  const KINDS: { key: ContentKind; label: string }[] = [
    { key: "mod", label: "Mods" },
    { key: "resourcepack", label: "Resource packs" },
    { key: "shader", label: "Shaders" },
  ];

  let targetId = $state<string | null>(null);
  // svelte-ignore state_referenced_locally
  let kind = $state<ContentKind>(initialKind ?? "mod");
  let query = $state("");
  let hits = $state<Hit[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let menuOpen = $state(false);
  let installed = $state<Set<string>>(new Set());
  let installing = $state<Record<string, boolean>>({});
  let note = $state<string | null>(null);
  let iris = $state<"ok" | "off" | "missing">("ok");
  let irisBusy = $state(false);

  const target = $derived<Profile | null>(store.profiles.find((p) => p.id === targetId) ?? null);
  const needsLoader = $derived(!!target && target.loader === "vanilla" && kind !== "resourcepack");

  $effect(() => {
    if (targetId === null) targetId = initialProfile ?? store.profiles.find((p) => p.loader !== "vanilla")?.id ?? store.profiles[0]?.id ?? null;
  });
  $effect(() => {
    if (target) tintFor(target);
  });

  async function loadInstalled(id: string) {
    const list = await api.contentList(id);
    installed = new Set(list.map((i) => i.projectId));
    iris = irisState(list);
  }

  // Instala Iris (o lo activa si estaba desactivado) en el perfil elegido.
  async function fixIris() {
    if (!target) return;
    irisBusy = true;
    note = null;
    try {
      if (iris === "off") {
        await api.contentToggle(target.id, IRIS_ID, true);
        note = t(`Iris activado en ${target.name}.`, `Iris enabled in ${target.name}.`);
      } else {
        const done = await api.modrinthInstall(target.id, IRIS_ID);
        const extra = done.filter((t) => !t.startsWith("Iris"));
        note = extra.length ? t(`Iris instalado en ${target.name}, con ${extra.join(", ")}.`, `Iris installed in ${target.name}, with ${extra.join(", ")}.`) : t(`Iris instalado en ${target.name}.`, `Iris installed in ${target.name}.`);
      }
      await loadInstalled(target.id);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      irisBusy = false;
    }
  }

  // Búsqueda: espera 350 ms, descarta respuestas viejas y mantiene los resultados anteriores mientras tanto.
  let seq = 0;
  $effect(() => {
    const t = target, k = kind, q = query;
    if (!t) return;
    loadInstalled(t.id);
    if (t.loader === "vanilla" && k !== "resourcepack") {
      hits = [];
      total = 0;
      return;
    }
    const mine = ++seq;
    loading = true;
    const timer = setTimeout(async () => {
      try {
        const page = await api.modrinthSearch(t.id, q, k, 0);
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
    if (!target) return;
    const mine = seq;
    loading = true;
    try {
      const page = await api.modrinthSearch(target.id, query, kind, hits.length);
      if (mine === seq) hits = [...hits, ...page.hits];
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function install(h: Hit) {
    if (!target) return;
    installing[h.projectId] = true;
    note = null;
    try {
      const done = await api.modrinthInstall(target.id, h.projectId);
      const extra = done.filter((t) => t !== h.title);
      note = extra.length ? t(`${h.title} instalado en ${target.name}, con ${extra.join(", ")}.`, `${h.title} installed in ${target.name}, with ${extra.join(", ")}.`) : t(`${h.title} instalado en ${target.name}.`, `${h.title} installed in ${target.name}.`);
      await loadInstalled(target.id);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      installing[h.projectId] = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") menuOpen = false;
  }
</script>

<svelte:window onkeydown={onKey} onclick={(e) => menuOpen && !(e.target as Element).closest(".target") && (menuOpen = false)} />

<section class="view">
  <div class="ex-top">
    <div class="ex-row">
      <label class="h-search"><Icon name="search" size={14} /><input placeholder={t("Buscar en Modrinth", "Search Modrinth")} bind:value={query} /></label>
      <div class="h-select target">
        <button class="h-select-btn" class:open={menuOpen} onclick={() => (menuOpen = !menuOpen)} aria-haspopup="listbox" aria-expanded={menuOpen}>
          {#if target}
            <span class="tgt"><ProfileIcon p={target} size={20} />{target.name}<span class="muted small">· {target.mcVersion} {loaderLabel(target)}</span></span>
          {:else}
            <span class="muted">{t("Elegí un perfil", "Pick a profile")}</span>
          {/if}
          <span class="h-select-chev"><Icon name="chev" size={14} /></span>
        </button>
        {#if menuOpen}
          <div class="h-select-menu" role="listbox">
            {#each store.profiles as p (p.id)}
              <button class="h-select-opt" class:active={p.id === targetId} role="option" aria-selected={p.id === targetId}
                onclick={() => { targetId = p.id; menuOpen = false; }}>
                <span class="tgt"><ProfileIcon {p} size={20} />{p.name}<span class="muted small">· {p.mcVersion} {loaderLabel(p)}</span></span>
                {#if p.id === targetId}<Icon name="check" size={14} />{/if}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    </div>
    <div class="ex-row">
      {#each KINDS as k (k.key)}
        <button class="h-tab" class:active={kind === k.key} onclick={() => (kind = k.key)}>{k.label}</button>
      {/each}
      <div class="spacer"></div>
      <span class="h-readout dim">MODRINTH{#if total} · {compact(total)} {t("RESULTADOS", "RESULTS")}{/if}{#if loading} · {t("BUSCANDO…", "SEARCHING…")}{/if}</span>
    </div>
  </div>

  <div class="results">
    {#if note}<div class="note"><span class="h-led"></span>{note}</div>{/if}
    {#if target && !needsLoader && kind === "shader" && iris !== "ok"}
      <div class="iris">
        <Icon name="warn" size={14} />
        <span>{iris === "off" ? t(`Iris está desactivado en ${target.name}: los shaders no se van a ver.`, `Iris is disabled in ${target.name}: shaders won’t show.`) : t(`Los shaders necesitan el mod Iris, y ${target.name} no lo tiene.`, `Shaders need the Iris mod, and ${target.name} doesn’t have it.`)}</span>
        <span class="spacer"></span>
        <button class="btn-txt" disabled={irisBusy} onclick={fixIris}>
          {#if iris === "off"}{irisBusy ? t("Activando…", "Enabling…") : t("Activar Iris", "Enable Iris")}{:else}<Icon name="download" size={13} stroke={2} />{irisBusy ? t("Instalando…", "Installing…") : t("Instalar Iris", "Install Iris")}{/if}
        </button>
      </div>
    {/if}
    {#if !target}
      <p class="sub">{t("Creá un perfil primero para instalarle contenido.", "Create a profile first to install content into it.")}</p>
    {:else if needsLoader}
      <div class="empty">
        <p class="sub">{t(`${target.name} es Vanilla: ${kind === "mod" ? "los mods" : "los shaders"} necesitan un perfil con Fabric o NeoForge. Elegí otro perfil arriba o creá uno nuevo.`, `${target.name} is Vanilla: ${kind === "mod" ? "mods" : "shaders"} need a profile with Fabric or NeoForge. Pick another profile above or create a new one.`)}</p>
        <button class="btn-txt" onclick={() => (store.newProfileOpen = true)}><Icon name="plus" size={13} stroke={2} />{t("Nuevo perfil", "New profile")}</button>
      </div>
    {:else if error}
      <p class="err">{error}</p>
    {:else if hits.length === 0 && !loading}
      <p class="sub">{t(`Sin resultados${query ? ` para “${query}”` : ""}.`, `No results${query ? ` for “${query}”` : ""}.`)}</p>
    {:else}
      {#each hits as h (h.projectId)}
        <div class="res">
          {#if h.iconUrl}
            <img class="ico-img" src={h.iconUrl} alt="" loading="lazy" />
          {:else}
            <div class="pico" style="--s:52px;--h:{(h.title.charCodeAt(0) * 37) % 360}">{h.title[0]}</div>
          {/if}
          <div class="mid">
            <div class="res-t"><b>{h.title}</b><span>por {h.author}</span></div>
            <p>{h.description}</p>
            <div class="tags">{#each h.categories.slice(0, 4) as c (c)}<span class="tag">{c}</span>{/each}</div>
          </div>
          <div class="res-side">
            <span class="h-readout">{compact(h.downloads)} DESCARGAS</span>
            {#if installed.has(h.projectId)}
              <span class="h-chip">{t("Instalado", "Installed")}</span>
            {:else}
              <button class="btn-txt" disabled={installing[h.projectId]} onclick={() => install(h)}>
                <Icon name="download" size={13} stroke={2} />{installing[h.projectId] ? t("Instalando…", "Installing…") : t("Instalar", "Install")}
              </button>
            {/if}
          </div>
        </div>
      {/each}
      {#if hits.length < total}
        <button class="h-more" disabled={loading} onclick={more}>{t("Ver más", "Show more")} ({compact(total - hits.length)})</button>
      {/if}
    {/if}
  </div>
</section>

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .ex-top { display: flex; flex-direction: column; gap: 12px; padding: 20px 26px 12px; border-bottom: 1px solid var(--line-soft); }
  .ex-row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .ex-row .h-search { flex: 1; min-width: 220px; padding: 7px 13px; }
  .ex-row .h-search input { font-size: 12.5px; }
  .target { width: 300px; }
  .target .h-select-menu { max-height: 300px; }
  .tgt { display: inline-flex; align-items: center; gap: 8px; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .tgt :global(.pico) { border-radius: 5px; font-size: 9px; box-shadow: none; }
  .small { font-size: 11px; }

  .results { flex: 1; min-height: 0; overflow-y: auto; padding: 14px 26px 30px; display: flex; flex-direction: column; gap: 6px; }
  .res { display: grid; grid-template-columns: 52px 1fr auto; gap: 14px; align-items: center; padding: 10px 12px; border-radius: 12px; border: 1px solid transparent; }
  .res:hover { background: rgba(255,255,255,.03); border-color: var(--line-soft); }
  .ico-img { width: 52px; height: 52px; border-radius: 13px; object-fit: cover; background: rgba(255,255,255,.04); box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .mid { min-width: 0; }
  .res-t { display: flex; align-items: baseline; gap: 8px; flex-wrap: wrap; }
  .res-t b { font-size: 14px; }
  .res-t span { font-size: 11.5px; color: var(--muted); }
  .res p { font-size: 12px; color: var(--muted); margin: 3px 0 6px; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .res-side { display: flex; flex-direction: column; align-items: flex-end; gap: 8px; }
  .tags { display: flex; gap: 5px; flex-wrap: wrap; }
  .tag { font-size: 10.5px; color: var(--muted); padding: 1px 7px; border-radius: var(--r-pill); background: rgba(255,255,255,.04); text-transform: capitalize; }
  .iris { display: flex; align-items: center; gap: 10px; padding: 8px 8px 8px 12px; margin-bottom: 6px; border-radius: 12px; background: color-mix(in srgb, var(--signal-warn) 7%, transparent); border: 1px solid color-mix(in srgb, var(--signal-warn) 30%, transparent); font-size: 12px; color: var(--signal-warn); }
  .iris span:not(.spacer) { color: var(--text); }
  .spacer { flex: 1; }
  .note { display: flex; align-items: center; gap: 10px; padding: 10px 12px; margin-bottom: 6px; border-radius: 12px; background: rgba(var(--accent-rgb),.08); border: 1px solid rgba(var(--accent-rgb),.25); font-size: 12px; }
  .empty { display: flex; flex-direction: column; gap: 12px; align-items: flex-start; max-width: 520px; }
  .empty .sub { line-height: 1.5; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .h-more { align-self: center; margin-top: 8px; }
</style>
