<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Mundos de un perfil: el último jugado primero, con "Entrar" para abrir el juego directo en
  // ese mundo (Quick Play, Minecraft 1.20+). Plano, como Contenido: filas, sin tarjetas.
  import Icon from "./Icon.svelte";
  import { api, worldIconUrl, type Profile, type World, type WorldsView } from "$lib/api";
  import { ago, store } from "$lib/store.svelte";

  let { p, busy = false }: { p: Profile; busy?: boolean } = $props();

  let view = $state<WorldsView | null>(null);
  let error = $state<string | null>(null);

  async function load() {
    const id = p.id;
    try {
      const v = await api.worldsList(id);
      if (id !== p.id) return;
      view = v;
      error = null;
    } catch (e) {
      if (id === p.id) error = String(e);
    }
  }
  $effect(() => {
    void p.id;
    view = null;
    load();
  });
  // Al cerrar el juego: mundos nuevos y "último jugado" al día.
  let wasBusy = false;
  $effect(() => {
    if (wasBusy && !busy) load();
    wasBusy = busy;
  });

  const MODE: Record<World["mode"], () => string> = {
    survival: () => t("Supervivencia", "Survival"),
    creative: () => t("Creativo", "Creative"),
    adventure: () => t("Aventura", "Adventure"),
    spectator: () => t("Espectador", "Spectator"),
  };
  const noQuickPlay = $derived(view?.quickPlay === false);
</script>

<div class="bar">
  <span class="lbl">{t("Mundos", "Worlds")}</span>
  {#if view}<span class="h-readout dim">{view.worlds.length}</span>{/if}
  <div class="spacer"></div>
  <button class="btn-txt" onclick={() => api.openWorldsDir(p.id)}><Icon name="folder" size={13} />{t("Abrir carpeta", "Open folder")}</button>
</div>

{#if noQuickPlay}
  <p class="note">{t(`Minecraft ${p.mcVersion} no permite entrar directo a un mundo (desde 1.20 sí): usá Jugar y elegilo en el menú.`, `Minecraft ${p.mcVersion} can’t open a world directly (1.20 and newer can): use Play and pick it from the menu.`)}</p>
{/if}

{#if error}
  <p class="sub err">{error}</p>
{:else if !view}
  <p class="sub">{t("Buscando mundos…", "Looking for worlds…")}</p>
{:else if view.worlds.length === 0}
  <div class="empty">
    <span class="h-ghost-icon static"><Icon name="image" size={20} /></span>
    <p class="sub">{t("Todavía no hay mundos en este perfil. Se crean adentro del juego, en", "No worlds in this profile yet. They’re created in game, in")} <b>{t("Un jugador", "Singleplayer")}</b>.</p>
  </div>
{:else}
  <div class="worlds">
    {#each view.worlds as w (w.folder)}
      <div class="world">
        {#if w.icon}
          <img class="wico" src={worldIconUrl(p.id, w.folder)} alt="" loading="lazy" />
        {:else}
          <div class="pico" style="--s:48px;--h:{((w.name.charCodeAt(0) || 80) * 37) % 360}">{w.name[0] ?? "?"}</div>
        {/if}
        <div class="wname">
          <span class="t">{w.name}</span>
          <span class="meta">
            {#if w.hardcore}<span class="hc">Hardcore</span>{:else}{MODE[w.mode]()}{/if}
            {#if w.version}<span class="dim">· {w.version}</span>{/if}
            <span class="dim">· {ago(w.lastPlayed)}</span>
          </span>
          {#if w.folder !== w.name}<span class="folder" title={t("Carpeta en saves", "Folder in saves")}>{w.folder}</span>{/if}
        </div>
        <button class="h-primary wide enter" disabled={busy || noQuickPlay} title={noQuickPlay ? t("Esta versión no permite entrar directo", "This version can’t open a world directly") : t(`Abrir el juego directo en «${w.name}»`, `Open the game straight into “${w.name}”`)}
          onclick={() => store.play(p.id, w.folder)}>
          <Icon name="play" size={13} />{t("Entrar", "Enter")}
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 10px; margin-bottom: 12px; }
  .spacer { flex: 1; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); }
  .note { font-size: 12px; color: var(--signal-warn); margin: -4px 0 10px; }
  .err { color: var(--signal-danger-text); }
  .empty { display: flex; align-items: center; gap: 12px; padding: 18px 16px; border-radius: 12px; border: 1px dashed var(--line); }
  .empty .static { pointer-events: none; }
  .empty b { color: var(--text); }
  .worlds { display: flex; flex-direction: column; gap: 2px; }
  .world { display: grid; grid-template-columns: 48px 1fr auto; gap: 14px; align-items: center; padding: 8px 10px; border-radius: var(--r-md); }
  .world:hover { background: rgba(255,255,255,.035); }
  .wico { width: 48px; height: 48px; border-radius: 10px; image-rendering: pixelated; object-fit: cover; background: rgba(255,255,255,.04); box-shadow: 0 4px 10px rgba(0,0,0,.35); }
  .wname { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .t { font-size: 13.5px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .meta { font-family: var(--font-hud); font-size: 10px; letter-spacing: .04em; text-transform: uppercase; color: var(--text); display: flex; gap: 5px; flex-wrap: wrap; }
  .meta .dim { color: var(--muted); }
  .hc { color: var(--signal-danger-text); }
  .folder { font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .enter { display: flex; align-items: center; gap: 6px; padding: 8px 16px; font-size: 12.5px; }
  .enter:disabled { cursor: default; opacity: .4; }
</style>
