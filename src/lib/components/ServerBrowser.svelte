<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Servidores de Modrinth, desde Mundos de un perfil. Cada uno dice qué pide: un modpack (se
  // instala como perfil nuevo con el servidor ya en su lista, o se agrega si ya hay un perfil de
  // ese modpack) o Minecraft sin mods en ciertas versiones (se agrega a este perfil).
  import Icon from "./Icon.svelte";
  import { api, type Profile, type SavedServer, type ServerListing } from "$lib/api";
  import { compact, store } from "$lib/store.svelte";

  let { p, saved, onadded, onclose }: {
    p: Profile;
    /** Lo que ya está en la lista de este perfil. */
    saved: SavedServer[];
    onadded: (list: SavedServer[]) => void;
    onclose: () => void;
  } = $props();

  // Categorías de servidores de Modrinth (`/v2/tag/category`), las más usadas.
  const CATS: [string, () => string][] = [
    ["smp", () => "SMP"],
    ["survival-mode", () => t("Supervivencia", "Survival")],
    ["vanilla-like", () => t("Estilo vanilla", "Vanilla-like")],
    ["minigames", () => t("Minijuegos", "Minigames")],
    ["skyblock", () => "Skyblock"],
    ["pvp", () => "PvP"],
    ["rpg", () => "RPG"],
    ["pokemon", () => "Pokémon"],
    ["factions", () => t("Facciones", "Factions")],
    ["creative-mode", () => t("Creativo", "Creative")],
    ["parkour", () => "Parkour"],
    ["economy", () => t("Economía", "Economy")],
  ];

  let query = $state("");
  let cats = $state<string[]>([]);
  let hits = $state<ServerListing[]>([]);
  let total = $state(0);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let busy = $state<Record<string, boolean>>({});
  let done = $state<Record<string, string>>({});
  // svelte-ignore state_referenced_locally
  let inList = $state(new Set(saved.map((s) => s.address.toLowerCase())));

  let seq = 0;
  $effect(() => {
    const q = query, f = { categories: [...cats] };
    const mine = ++seq;
    loading = true;
    const timer = setTimeout(async () => {
      try {
        const page = await api.serversSearch(q, 0, f);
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
      const page = await api.serversSearch(query, hits.length, { categories: cats });
      if (mine !== seq) return;
      const seen = new Set(hits.map((h) => h.projectId));
      hits = [...hits, ...page.hits.filter((h) => !seen.has(h.projectId))];
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  /** El perfil que ya es ese modpack (este primero). */
  function packProfile(h: ServerListing): Profile | null {
    if (h.content.kind !== "modpack") return null;
    const pid = h.content.projectId;
    return [p, ...store.profiles.filter((x) => x.id !== p.id)].find((x) => x.pack?.projectId === pid) ?? null;
  }

  /** Qué pide, en una línea. */
  function needs(h: ServerListing): string {
    const c = h.content;
    if (c.kind === "modpack") return t(`Modpack: ${c.name || h.title}`, `Modpack: ${c.name || h.title}`);
    if (c.kind === "vanilla") return c.versions.length ? `Vanilla ${c.recommended ?? c.versions[c.versions.length - 1]}` : "Vanilla";
    return "";
  }
  /** Un servidor vanilla que no lista la versión de este perfil (puede entrar igual si acepta varias). */
  const otherVersion = (h: ServerListing) => h.content.kind === "vanilla" && h.content.versions.length > 0 && !h.content.versions.includes(p.mcVersion);

  async function addTo(h: ServerListing, profile: Profile) {
    busy[h.projectId] = true;
    try {
      const list = await api.serverAdd(profile.id, h.title, h.address);
      if (profile.id === p.id) {
        onadded(list);
        inList.add(h.address.toLowerCase());
        inList = new Set(inList);
      }
      done[h.projectId] = profile.id === p.id ? t("Agregado", "Added") : t(`Agregado a ${profile.name}`, `Added to ${profile.name}`);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      busy[h.projectId] = false;
    }
  }

  async function installPack(h: ServerListing) {
    if (h.content.kind !== "modpack") return;
    busy[h.projectId] = true;
    try {
      const np = await api.modpackInstall({ kind: "modrinth", projectId: h.content.projectId, versionId: h.content.versionId }, { name: h.title, address: h.address });
      await store.refresh();
      onclose();
      store.open(np.id);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
      busy[h.projectId] = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="h-modal sb" role="dialog" aria-modal="true" aria-labelledby="sb-title">
    <div class="m-head">
      <div><span class="h-tag">{t("SERVIDORES · MODRINTH", "SERVERS · MODRINTH")}</span><h2 id="sb-title">{t("Buscar servidores", "Find servers")}</h2></div>
      <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
    </div>

    <label class="h-search"><Icon name="search" size={14} /><input placeholder={t("Buscar por nombre", "Search by name")} bind:value={query} /></label>
    <div class="cats">
      {#each CATS as [id, name] (id)}
        <button class="h-chip cat" class:on={cats.includes(id)} onclick={() => (cats = cats.includes(id) ? cats.filter((c) => c !== id) : [...cats, id])}>{name()}</button>
      {/each}
      <span class="spacer"></span>
      <span class="h-readout dim">{#if total}{compact(total)} {t("SERVIDORES", "SERVERS")}{/if}{#if loading} · {t("BUSCANDO…", "SEARCHING…")}{/if}</span>
    </div>

    <div class="list">
      {#if error}
        <p class="err">{error}</p>
      {:else if hits.length === 0 && !loading}
        <p class="sub">{t("Sin resultados.", "No results.")}</p>
      {:else}
        {#each hits as h (h.projectId)}
          {@const pp = packProfile(h)}
          <div class="res">
            {#if h.iconUrl}<img class="ico" src={h.iconUrl} alt="" loading="lazy" />{:else}<div class="pico" style="--s:46px;--h:{(h.title.charCodeAt(0) * 37) % 360}">{h.title[0]}</div>{/if}
            <div class="mid">
              <div class="res-t">
                <b>{h.title}</b>
                {#if h.playersOnline !== null}<span class="online"><span class="h-led"></span>{compact(h.playersOnline)} {t("jugando", "playing")}</span>{:else}<span class="online off">{t("sin respuesta", "no response")}</span>{/if}
              </div>
              <p>{h.description}</p>
              <span class="line">{h.address}{#if needs(h)}{" · "}<span class:warnv={otherVersion(h)}>{needs(h)}</span>{/if}{#if h.country}{` · ${h.country}`}{/if}</span>
            </div>
            <div class="act">
              {#if done[h.projectId]}
                <span class="ok"><Icon name="check" size={13} />{done[h.projectId]}</span>
              {:else if inList.has(h.address.toLowerCase())}
                <span class="h-chip">{t("En la lista", "In the list")}</span>
              {:else if h.content.kind === "modpack" && pp}
                <button class="btn-txt" disabled={busy[h.projectId]} title={t(`Ya tenés el modpack en «${pp.name}»`, `You already have the modpack in “${pp.name}”`)} onclick={() => addTo(h, pp)}>
                  <Icon name="plus" size={13} stroke={2} />{pp.id === p.id ? t("Agregar", "Add") : t(`Agregar a ${pp.name}`, `Add to ${pp.name}`)}
                </button>
              {:else if h.content.kind === "modpack"}
                <button class="btn-txt" disabled={busy[h.projectId]} title={t("Crea un perfil nuevo con el modpack del servidor y lo deja en su lista", "Creates a new profile with the server’s modpack and adds the server to it")} onclick={() => installPack(h)}>
                  <Icon name="download" size={13} stroke={2} />{busy[h.projectId] ? t("Creando…", "Creating…") : t("Instalar modpack", "Install modpack")}
                </button>
              {:else}
                <button class="btn-txt" disabled={busy[h.projectId]} title={otherVersion(h) ? t(`El servidor dice Minecraft ${h.content.kind === "vanilla" ? h.content.versions.join(", ") : ""}; este perfil es ${p.mcVersion}`, `The server says Minecraft ${h.content.kind === "vanilla" ? h.content.versions.join(", ") : ""}; this profile is ${p.mcVersion}`) : ""} onclick={() => addTo(h, p)}>
                  <Icon name="plus" size={13} stroke={2} />{t("Agregar", "Add")}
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
  </div>
</div>

<style>
  .sb { width: 680px; max-width: calc(100vw - 40px); height: min(680px, calc(100vh - 60px)); padding: 20px 22px; display: flex; flex-direction: column; gap: 12px; }
  .sb > .h-search { padding: 7px 13px; }
  .sb > .h-search input { font-size: 12.5px; }
  .cats { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .cat { cursor: pointer; }
  .cat.on { color: var(--accent-text); border-color: rgba(var(--accent-rgb), .45); background: rgba(var(--accent-rgb), .12); }
  .spacer { flex: 1; }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; margin: 0 -6px; padding: 0 6px; }
  .res { display: grid; grid-template-columns: 46px 1fr auto; gap: 14px; align-items: center; padding: 10px; border-radius: 12px; }
  .res:hover { background: rgba(255,255,255,.035); }
  .ico { width: 46px; height: 46px; border-radius: 12px; object-fit: cover; background: rgba(255,255,255,.04); box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .mid { min-width: 0; }
  .res-t { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .res-t b { font-size: 13.5px; }
  .online { display: inline-flex; align-items: center; gap: 5px; font-family: var(--font-hud); font-size: 10px; color: var(--accent-text); }
  .online .h-led { width: 6px; height: 6px; }
  .online.off { color: var(--muted); }
  .res p { font-size: 12px; color: var(--muted); margin: 3px 0 4px; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .line { font-size: 11px; color: var(--muted); }
  .warnv { color: var(--signal-warn); }
  .act { display: flex; align-items: center; }
  .ok { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--accent-text); max-width: 170px; }
  .btn-txt:disabled { opacity: .5; cursor: default; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .h-more { align-self: center; margin-top: 8px; }
</style>
