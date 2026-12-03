<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Mundos y servidores de un perfil. Mundos: los fijados arriba y los tres más jugados (tiempo
  // real de las estadísticas del mundo); el resto en "Ver todos". Servidores: la lista del juego
  // (servers.dat) con ícono, MOTD, jugadores y señal, "Entrar" directo y "Buscar servidores"
  // en Modrinth. Plano, como Contenido: filas, sin tarjetas.
  import Icon from "./Icon.svelte";
  import ServerBrowser from "./ServerBrowser.svelte";
  import { api, worldIconUrl, type Profile, type SavedServer, type ServerStatus, type World, type WorldsView } from "$lib/api";
  import { ago, store } from "$lib/store.svelte";

  let { p, busy = false }: { p: Profile; busy?: boolean } = $props();

  let view = $state<WorldsView | null>(null);
  let error = $state<string | null>(null);
  let showAll = $state(false);

  let servers = $state<SavedServer[] | null>(null);
  let serversError = $state<string | null>(null);
  /** Dirección → estado del ping. */
  let status = $state<Record<string, ServerStatus | "loading" | "error">>({});
  let adding = $state(false);
  let newName = $state("");
  let newAddress = $state("");
  let addError = $state<string | null>(null);
  let browsing = $state(false);

  const TOP = 3;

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

  async function loadServers() {
    const id = p.id;
    try {
      const list = await api.serversList(id);
      if (id !== p.id) return;
      servers = list;
      serversError = null;
      for (const s of list) ping(s.address);
    } catch (e) {
      if (id === p.id) serversError = String(e);
    }
  }

  async function ping(address: string) {
    const id = p.id;
    status[address] = "loading";
    try {
      const st = await api.serverPing(address, id);
      if (id === p.id) status[address] = st;
    } catch {
      if (id === p.id) status[address] = "error";
    }
  }

  $effect(() => {
    void p.id;
    view = null;
    servers = null;
    status = {};
    showAll = false;
    adding = false;
    load();
    loadServers();
  });
  // Al cerrar el juego: mundos nuevos, tiempo jugado y servidores agregados adentro, al día.
  let wasBusy = false;
  $effect(() => {
    if (wasBusy && !busy) {
      load();
      loadServers();
    }
    wasBusy = busy;
  });

  const MODE: Record<World["mode"], () => string> = {
    survival: () => t("Supervivencia", "Survival"),
    creative: () => t("Creativo", "Creative"),
    adventure: () => t("Aventura", "Adventure"),
    spectator: () => t("Espectador", "Spectator"),
  };
  const noQuickPlay = $derived(view?.quickPlay === false);

  // Fijados arriba (en el orden de último jugado); después los más jugados.
  const pinned = $derived(view ? view.worlds.filter((w) => w.pinned) : []);
  const byPlay = $derived(view ? view.worlds.filter((w) => !w.pinned).sort((a, b) => b.playSecs - a.playSecs || b.lastPlayed - a.lastPlayed) : []);
  const shown = $derived(showAll ? [...pinned, ...(view?.worlds.filter((w) => !w.pinned) ?? [])] : [...pinned, ...byPlay.slice(0, TOP)]);
  const hidden = $derived(view ? view.worlds.length - pinned.length - Math.min(TOP, byPlay.length) : 0);

  async function togglePin(w: World) {
    try {
      await api.worldsPin(p.id, w.folder, !w.pinned);
      await load();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }

  /** 3725 s → "1 h 2 min jugados" */
  function played(secs: number): string {
    if (secs < 60) return "";
    const h = Math.floor(secs / 3600), m = Math.floor((secs % 3600) / 60);
    const txt = h ? (h >= 10 || !m ? `${h} h` : `${h} h ${m} min`) : `${m} min`;
    return t(`${txt} jugados`, `${txt} played`);
  }

  async function addServer(e: Event) {
    e.preventDefault();
    addError = null;
    try {
      const addr = newAddress.trim();
      servers = await api.serverAdd(p.id, newName.trim() || addr, addr);
      ping(addr);
      adding = false;
      newName = "";
      newAddress = "";
    } catch (err) {
      addError = String(err);
    }
  }

  async function removeServer(s: SavedServer) {
    try {
      servers = await api.serverRemove(p.id, s.address);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }

  /** Barras de señal como las del juego (5 = menos de 150 ms). */
  function bars(ms: number): number {
    return ms < 150 ? 5 : ms < 300 ? 4 : ms < 600 ? 3 : ms < 1000 ? 2 : 1;
  }
  const fmt = (n: number) => n.toLocaleString("es-AR");
</script>

<!-- Mundos -->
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
  <div class="rows">
    {#each shown as w, i (w.folder)}
      {#if i === pinned.length && pinned.length > 0}<div class="sep" aria-hidden="true"></div>{/if}
      <div class="row">
        {#if w.icon}
          <img class="ico pix" src={worldIconUrl(p.id, w.folder)} alt="" loading="lazy" />
        {:else}
          <div class="pico" style="--s:48px;--h:{((w.name.charCodeAt(0) || 80) * 37) % 360}">{w.name[0] ?? "?"}</div>
        {/if}
        <div class="rname">
          <span class="t">{w.name}{#if w.pinned}<span class="pinmark" title={t("Fijado", "Pinned")}><Icon name="pin" size={11} stroke={2} /></span>{/if}</span>
          <span class="meta">
            {#if w.hardcore}<span class="hc">Hardcore</span>{:else}{MODE[w.mode]()}{/if}
            {#if w.version}<span class="dim">· {w.version}</span>{/if}
            {#if played(w.playSecs)}<span class="dim">· {played(w.playSecs)}</span>{/if}
            <span class="dim">· {ago(w.lastPlayed)}</span>
          </span>
          {#if w.folder !== w.name}<span class="folder" title={t("Carpeta en saves", "Folder in saves")}>{w.folder}</span>{/if}
        </div>
        <div class="side">
          <button class="h-ghost-icon pin" class:on={w.pinned} title={w.pinned ? t("Desfijar", "Unpin") : t("Fijar arriba", "Pin to top")} aria-label={w.pinned ? t(`Desfijar ${w.name}`, `Unpin ${w.name}`) : t(`Fijar ${w.name}`, `Pin ${w.name}`)} onclick={() => togglePin(w)}>
            <Icon name="pin" size={14} />
          </button>
          <button class="h-primary wide enter" disabled={busy || noQuickPlay} title={noQuickPlay ? t("Esta versión no permite entrar directo", "This version can’t open a world directly") : t(`Abrir el juego directo en «${w.name}»`, `Open the game straight into “${w.name}”`)}
            onclick={() => store.play(p.id, w.folder)}>
            <Icon name="play" size={13} />{t("Entrar", "Enter")}
          </button>
        </div>
      </div>
    {/each}
  </div>
  {#if hidden > 0 || showAll}
    <button class="h-more" onclick={() => (showAll = !showAll)}>{showAll ? t("Ver menos", "Show less") : t(`Ver todos (${hidden} más)`, `Show all (${hidden} more)`)}</button>
  {/if}
{/if}

<!-- Servidores -->
<div class="bar servers-bar">
  <span class="lbl">{t("Servidores", "Servers")}</span>
  {#if servers}<span class="h-readout dim">{servers.length}</span>{/if}
  <div class="spacer"></div>
  {#if servers?.length}
    <button class="h-ghost-icon" title={t("Actualizar estado", "Refresh status")} aria-label={t("Actualizar estado", "Refresh status")} onclick={() => servers?.forEach((s) => ping(s.address))}><Icon name="refresh" size={14} /></button>
  {/if}
  <button class="btn-txt" onclick={() => { adding = !adding; addError = null; }}><Icon name="plus" size={13} />{t("Agregar", "Add")}</button>
  <button class="btn-txt" onclick={() => (browsing = true)}><Icon name="search" size={13} />{t("Buscar servidores", "Find servers")}</button>
</div>

{#if adding}
  <form class="addform" onsubmit={addServer}>
    <label class="h-search"><input placeholder={t("Nombre (opcional)", "Name (optional)")} bind:value={newName} maxlength="64" /></label>
    <label class="h-search addr"><input placeholder={t("Dirección: play.ejemplo.com", "Address: play.example.com")} bind:value={newAddress} maxlength="255" /></label>
    <button class="h-primary" type="submit" disabled={!newAddress.trim()}>{t("Agregar", "Add")}</button>
    <button class="h-ghost-icon" type="button" aria-label={t("Cancelar", "Cancel")} onclick={() => (adding = false)}><Icon name="close" size={13} /></button>
  </form>
  {#if addError}<p class="sub err">{addError}</p>{/if}
{/if}

{#if serversError}
  <p class="sub err">{serversError}</p>
{:else if !servers}
  <p class="sub">{t("Leyendo servidores…", "Reading servers…")}</p>
{:else if servers.length === 0}
  <div class="empty">
    <span class="h-ghost-icon static"><Icon name="cube" size={20} /></span>
    <p class="sub">{t("No hay servidores en este perfil. Agregá uno con su dirección o buscá en Modrinth.", "No servers in this profile. Add one by address or find one on Modrinth.")}</p>
  </div>
{:else}
  <div class="rows">
    {#each servers as s (s.address)}
      {@const st = status[s.address]}
      {@const ok = st && st !== "loading" && st !== "error" ? st : null}
      <div class="row server">
        {#if ok?.icon ?? s.icon}
          <img class="ico pix" src={ok?.icon ?? s.icon} alt="" />
        {:else}
          <div class="pico" style="--s:48px;--h:{((s.name.charCodeAt(0) || 80) * 37) % 360}">{s.name[0] ?? "?"}</div>
        {/if}
        <div class="rname">
          <span class="t">{s.name}</span>
          {#if ok}
            <span class="motd">{#each ok.motd as m, j (j)}<span style:color={m.color} class:b={m.bold} class:i={m.italic} class:u={m.underline} class:s={m.strike}>{m.text}</span>{/each}</span>
          {:else if st === "error"}
            <span class="motd off">{t("No responde", "Not responding")}</span>
          {:else}
            <span class="motd dim">{t("Consultando…", "Pinging…")}</span>
          {/if}
          <span class="folder">{s.address}{#if ok?.version}{` · ${ok.version}`}{/if}</span>
        </div>
        <div class="side">
          <button class="h-ghost-icon del" title={t("Quitar de la lista", "Remove from list")} aria-label={t(`Quitar ${s.name}`, `Remove ${s.name}`)} onclick={() => removeServer(s)}><Icon name="trash" size={14} /></button>
          <div class="sig">
            {#if ok}<span class="h-readout dim">{fmt(ok.playersOnline)}/{fmt(ok.playersMax)}</span>{/if}
            <span class="bars" class:warn={ok && ok.latencyMs >= 600} class:dead={st === "error"} title={ok ? `${ok.latencyMs} ms` : st === "error" ? t("Sin conexión", "No connection") : ""}>
              {#each [1, 2, 3, 4, 5] as n (n)}<span class="bar-i" class:lit={ok ? n <= bars(ok.latencyMs) : false} style:height="{3 + n * 2.4}px"></span>{/each}
            </span>
            {#if ok}<span class="ms">{ok.latencyMs} ms</span>{/if}
          </div>
          <button class="h-primary wide enter" disabled={busy} title={t(`Abrir el juego directo en ${s.address}`, `Open the game straight into ${s.address}`)} onclick={() => store.play(p.id, undefined, s.address)}>
            <Icon name="play" size={13} />{t("Entrar", "Join")}
          </button>
        </div>
      </div>
    {/each}
  </div>
{/if}

{#if browsing}
  <ServerBrowser {p} saved={servers ?? []} onadded={(list) => { servers = list; list.forEach((s) => !status[s.address] && ping(s.address)); }} onclose={() => (browsing = false)} />
{/if}

<style>
  .bar { display: flex; align-items: center; gap: 10px; margin-bottom: 12px; }
  .servers-bar { margin-top: 26px; }
  .spacer { flex: 1; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); }
  .note { font-size: 12px; color: var(--signal-warn); margin: -4px 0 10px; }
  .err { color: var(--signal-danger-text); }
  .empty { display: flex; align-items: center; gap: 12px; padding: 18px 16px; border-radius: 12px; border: 1px dashed var(--line); }
  .empty .static { pointer-events: none; }
  .empty b { color: var(--text); }
  .rows { display: flex; flex-direction: column; gap: 2px; }
  .sep { height: 1px; background: var(--line-soft); margin: 4px 10px; }
  .row { display: grid; grid-template-columns: 48px 1fr auto; gap: 14px; align-items: center; padding: 8px 10px; border-radius: var(--r-md); }
  .row:hover { background: rgba(255,255,255,.035); }
  .ico { width: 48px; height: 48px; border-radius: 10px; object-fit: cover; background: rgba(255,255,255,.04); box-shadow: 0 4px 10px rgba(0,0,0,.35); }
  .pix { image-rendering: pixelated; }
  .rname { min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .t { font-size: 13.5px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: flex; align-items: center; gap: 7px; }
  .pinmark { color: var(--accent-text); display: inline-flex; }
  .meta { font-family: var(--font-hud); font-size: 10px; letter-spacing: .04em; text-transform: uppercase; color: var(--text); display: flex; gap: 5px; flex-wrap: wrap; }
  .meta .dim { color: var(--muted); }
  .hc { color: var(--signal-danger-text); }
  .folder { font-size: 11px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .side { display: flex; align-items: center; gap: 10px; }
  .pin, .del { opacity: 0; transition: opacity 140ms ease; }
  .row:hover .pin, .row:hover .del, .pin:focus-visible, .del:focus-visible, .pin.on { opacity: 1; }
  .pin.on { color: var(--accent-text); }
  .enter { display: flex; align-items: center; gap: 6px; padding: 8px 16px; font-size: 12.5px; }
  .enter:disabled { cursor: default; opacity: .4; }
  .h-more { align-self: center; margin: 8px auto 0; display: block; }

  /* MOTD: gris como en el juego si no trae color, dos líneas como mucho */
  .motd { font-size: 12px; line-height: 1.35; color: #aaaaaa; white-space: pre-line; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .motd.off { color: var(--signal-danger-text); }
  .motd.dim { color: var(--muted); }
  .motd .b { font-weight: 700; }
  .motd .i { font-style: italic; }
  .motd .u { text-decoration: underline; }
  .motd .s { text-decoration: line-through; }
  .motd .u.s { text-decoration: underline line-through; }

  .sig { display: flex; align-items: center; gap: 8px; min-width: 150px; justify-content: flex-end; }
  .ms { font-family: var(--font-hud); font-size: 10px; color: var(--muted); min-width: 44px; text-align: right; }
  .bars { display: inline-flex; align-items: flex-end; gap: 2px; height: 16px; }
  .bar-i { width: 3px; border-radius: 1px; background: rgba(255,255,255,.14); }
  .bar-i.lit { background: var(--accent); box-shadow: 0 0 5px rgba(var(--accent-rgb), .55); }
  .bars.warn .bar-i.lit { background: var(--signal-warn); box-shadow: 0 0 5px rgba(245,184,75,.5); }
  .bars.dead .bar-i { background: rgba(239,68,68,.45); }

  .addform { display: flex; gap: 8px; align-items: center; margin: -2px 0 12px; }
  .addform .h-search { flex: 0 1 200px; padding: 6px 11px; }
  .addform .addr { flex: 1 1 260px; }
  .addform input { font-size: 12.5px; }
  .h-primary:disabled { opacity: .5; cursor: default; }
</style>
