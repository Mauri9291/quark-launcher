<script lang="ts">
  import { i18n, t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import ProfileStats from "./ProfileStats.svelte";
  import Readout from "./Readout.svelte";
  import ShotViewer from "./ShotViewer.svelte";
  import Tesseract from "./Tesseract.svelte";
  import { api, shotUrl, type Profile, type Shot } from "$lib/api";
  import { ago, loaderLabel, store, tintFor } from "$lib/store.svelte";
  import { onMount } from "svelte";

  let query = $state("");
  const hero = $derived(store.selected);
  const heroTask = $derived(hero ? store.task(hero.id) : null);
  const list = $derived(
    store.profiles.filter((p) => !query.trim() || p.name.toLowerCase().includes(query.trim().toLowerCase())),
  );

  const instrumentState = (p: Profile) => {
    const s = store.task(p.id).state;
    return s === "running" ? "running" : s === "installing" || s === "launching" ? "installing" : "idle";
  };
  const progressOf = (p: Profile) => {
    const t = store.task(p.id);
    if (t.state === "launching") return 1;
    return t.progress && t.progress.bytes_total ? t.progress.bytes_done / t.progress.bytes_total : 0;
  };
  const busy = (p: Profile) => store.task(p.id).state !== "stopped";

  function select(p: Profile) {
    store.selectedId = p.id;
    tintFor(p);
  }

  // ---------------------------------------------------------------------------
  // Fila de perfiles. Se mueve sola solo cuando el mouse está cerca de un borde (más rápido
  // cuanto más cerca), y con la rueda. En el medio queda quieta: seguir cada movimiento
  // del mouse mareaba. La posición se lleva en un número propio (no se relee scrollLeft,
  // que Windows redondea a píxeles físicos y dejaba la fila trabada a 2–3 px del inicio,
  // con el borde izquierdo difuminado aunque ya estuviera en el primero).
  // ---------------------------------------------------------------------------
  let strip = $state<HTMLDivElement>();
  let target = 0;
  let pos = 0;
  let mouseX: number | null = null; // 0–1 sobre la fila; null = afuera
  let atStart = $state(true);
  let atEnd = $state(true);
  const EDGE = 0.14; // franja de cada borde que mueve la fila
  const MAX_SPEED = 11; // px por cuadro en el borde mismo
  const reduce = $derived(store.reduceMotion);

  const maxScroll = () => (strip ? Math.max(0, strip.scrollWidth - strip.clientWidth) : 0);
  const clamp = (v: number) => Math.min(maxScroll(), Math.max(0, v));

  function follow(e: MouseEvent) {
    if (!strip) return;
    const r = strip.getBoundingClientRect();
    mouseX = (e.clientX - r.left) / r.width;
  }
  function wheel(e: WheelEvent) {
    if (!strip || maxScroll() <= 0) return;
    e.preventDefault();
    target = clamp(target + e.deltaY + e.deltaX);
  }

  // Teñir la app con el perfil bajo el mouse solo si se queda un momento (cruzar la fila
  // rápido no hace parpadear todos los colores).
  let tintTimer: ReturnType<typeof setTimeout> | undefined;
  function hoverTint(p: Profile | null) {
    clearTimeout(tintTimer);
    tintTimer = setTimeout(() => tintFor(p), p ? 140 : 0);
  }

  onMount(() => {
    let raf = 0;
    const tick = () => {
      if (strip) {
        if (mouseX !== null && !reduce) {
          const v = mouseX < EDGE ? -((EDGE - mouseX) / EDGE) : mouseX > 1 - EDGE ? (mouseX - (1 - EDGE)) / EDGE : 0;
          if (v) target = clamp(target + Math.sign(v) * v * v * MAX_SPEED);
        }
        target = clamp(target);
        const d = target - pos;
        pos = reduce || Math.abs(d) < 0.5 ? target : pos + d * 0.16;
        if (Math.abs(strip.scrollLeft - pos) >= 0.5) strip.scrollLeft = pos;
        const m = maxScroll();
        atStart = pos <= 1;
        atEnd = pos >= m - 1;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      clearTimeout(tintTimer);
    };
  });

  // Al elegir otro perfil, la fila lo trae a la vista.
  $effect(() => {
    const id = hero?.id;
    if (!strip || !id) return;
    const el = strip.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);
    if (!el) return;
    const left = el.offsetLeft - strip.offsetLeft;
    if (left < strip.scrollLeft || left + el.offsetWidth > strip.scrollLeft + strip.clientWidth) {
      target = Math.min(maxScroll(), Math.max(0, left - 40));
    }
  });

  // ---------------------------------------------------------------------------
  // Capturas del perfil elegido
  // ---------------------------------------------------------------------------
  let shots = $state<Shot[]>([]);
  let shotsFor = $state<string | null>(null);
  let showAllShots = $state(false);
  let viewer = $state<number | null>(null);
  // Vista previa = una fila llena: tantas como entren en el ancho (miniatura mínima 180 px, gap 10),
  // así con la ventana grande no queda media fila vacía.
  const SHOT_MIN = 180, SHOT_GAP = 10;
  let shotsWidth = $state(0);
  const SHOTS_PREVIEW = $derived(shotsWidth ? Math.max(1, Math.floor((shotsWidth + SHOT_GAP) / (SHOT_MIN + SHOT_GAP))) : 5);
  // Solo la lista de este perfil: mientras llega la nueva (o si el perfil está instalando y no
  // se pidió), las del perfil anterior se armaban con el id nuevo y salían rotas.
  const heroShots = $derived(shotsFor === hero?.id ? shots : []);
  const visibleShots = $derived(showAllShots ? heroShots : heroShots.slice(0, SHOTS_PREVIEW));

  $effect(() => {
    const id = hero?.id;
    // Al cerrar el juego puede haber capturas nuevas.
    const state = id ? store.task(id).state : null;
    // También mientras instala (un modpack recién creado): si no, no mostraba ni el aviso de
    // "todavía no hay capturas".
    if (!id || state === "running" || state === "launching") return;
    api.listScreenshots(id).then((s) => {
      if (hero?.id !== id) return;
      if (shotsFor !== id) showAllShots = false;
      shots = s;
      shotsFor = id;
    });
  });

  const fmtDate = (ms: number) => new Date(ms).toLocaleDateString(i18n.lang === "en" ? "en-US" : "es-AR", { day: "numeric", month: "short" });
</script>

<section class="view">
  <div class="scroll">
    {#if hero && heroTask}
      <span class="h-tag">{hero.id === store.profiles[0]?.id ? t("CONTINUAR", "CONTINUE") : t("PERFIL", "PROFILE")}</span>
      <div class="hero">
        <Tesseract size={170} state={instrumentState(hero)} progress={progressOf(hero)} />
        <div class="hero-meta">
          <div class="sub">{ago(hero.lastPlayed)}</div>
          <h1>{hero.name}</h1>
          <div class="chips">
            <span class="src">{hero.mcVersion}</span>
            <span class="src">{loaderLabel(hero)}</span>
            {#if hero.pack}<span class="packchip">{t("Modpack", "Modpack")}{hero.pack.versionNumber ? ` · v${hero.pack.versionNumber.replace(/^v/i, "")}` : ""}</span>{/if}
          </div>
          <Readout p={hero} />
        </div>
        <div class="hero-side">
          <button class="h-btn" title={t("Abrir el perfil (mundos, contenido, registro y ajustes)", "Open the profile (worlds, content, log and settings)")} aria-label={t("Abrir el perfil", "Open the profile")} onclick={() => store.open(hero.id)}><Icon name="sliders" size={17} /></button>
          <div class="hero-play">
            {#if heroTask.state === "running"}
              <button class="h-btn big danger" title={t("Cerrar el juego", "Close the game")} aria-label={t("Cerrar el juego", "Close the game")} onclick={() => store.stop(hero.id)}><Icon name="stop" size={22} /></button>
              <span class="lbl">{t("Cerrar", "Close")}</span>
            {:else}
              <button class="h-primary" title={t("Jugar", "Play")} aria-label={t("Jugar", "Play")} disabled={busy(hero)} onclick={() => store.play(hero.id)}><Icon name="play" size={26} /></button>
              <span class="lbl">{busy(hero) ? t("Preparando", "Preparing") : t("Jugar", "Play")}</span>
            {/if}
          </div>
        </div>
      </div>

      <div class="bar">
        <h2>{t("Tus perfiles", "Your profiles")}</h2>
        <span class="h-readout dim">{store.profiles.length}</span>
        <div class="spacer"></div>
        <label class="h-search"><Icon name="search" size={14} /><input placeholder={t("Buscar perfil", "Search profile")} bind:value={query} /></label>
      </div>

      <div
        class="strip"
        class:fade-l={!atStart}
        class:fade-r={!atEnd}
        role="list"
        bind:this={strip}
        onmousemove={follow}
        onwheel={wheel}
        onmouseleave={() => { mouseX = null; hoverTint(store.current); }}>
        {#each list as p (p.id)}
          <div class="inst" class:sel={p.id === hero.id} role="listitem" data-id={p.id} onmouseenter={() => hoverTint(p)}>
            <button class="inst-hit" aria-label={t(`Elegir ${p.name}`, `Select ${p.name}`)} title={t("Clic: elegir · Doble clic: abrir", "Click: select · Double click: open")} onclick={() => select(p)} ondblclick={() => store.open(p.id)}></button>
            <div class="inst-top">
              <ProfileIcon {p} />
              <div>
                <div class="inst-name">{p.name}</div>
                <div class="chips" style="margin-top:5px">
                  {#if p.pack}<span class="packchip">{t("Modpack", "Modpack")}</span>{#if p.pack.versionNumber}<span class="src pv">v{p.pack.versionNumber.replace(/^v/i, "")}</span>{/if}{:else}
                  <span class="src">{p.mcVersion}</span>
                  <span class="src">{loaderLabel(p)}</span>{/if}
                </div>
              </div>
            </div>
            <div class="inst-foot">
              <Readout {p} compact />
              {#if !busy(p)}
                <button class="h-btn qplay" aria-label={t(`Jugar ${p.name}`, `Play ${p.name}`)} onclick={() => store.play(p.id)}><Icon name="play" size={14} /></button>
              {/if}
            </div>
          </div>
        {/each}
        {#if !query}
          <button class="inst add" onclick={() => (store.newProfileOpen = true)}><Icon name="plus" size={16} stroke={2} />{t("Nuevo perfil", "New profile")}</button>
        {:else if list.length === 0}
          <p class="sub empty-q">{t(`Sin perfiles que coincidan con “${query}”.`, `No profiles match “${query}”.`)}</p>
        {/if}
      </div>

      <div class="bar sec-bar">
        <h2>{t("Estadísticas", "Stats")}</h2>
        <span class="muted small">{t(`de ${hero.name}`, `of ${hero.name}`)}</span>
      </div>
      <ProfileStats p={hero} />

      <div class="bar shots-bar">
        <h2>{t("Capturas", "Screenshots")}</h2>
        <span class="muted small">{t(`de ${hero.name}`, `of ${hero.name}`)}</span>
        {#if heroShots.length}<span class="h-readout dim">{heroShots.length}</span>{/if}
        <div class="spacer"></div>
        <button class="btn-txt" onclick={() => api.openScreenshotsDir(hero.id)}><Icon name="folder" size={13} />{t("Abrir carpeta", "Open folder")}</button>
      </div>
      {#if shotsFor === hero.id && heroShots.length === 0}
        <div class="no-shots">
          <span class="h-ghost-icon static"><Icon name="image" size={20} /></span>
          <p class="sub">{t("Todavía no hay capturas en este perfil. Adentro del juego se sacan con", "No screenshots in this profile yet. In game, take them with")} <b>F2</b>.</p>
        </div>
      {:else}
        <div class="shots" bind:clientWidth={shotsWidth}>
          {#each visibleShots as s, i (s.name)}
            <button class="shot" title={s.name} onclick={() => (viewer = i)}>
              <img src={shotUrl("thumb", hero.id, s.name)} alt="" loading="lazy" />
              <span class="when">{fmtDate(s.taken)}</span>
            </button>
          {/each}
        </div>
        {#if heroShots.length > SHOTS_PREVIEW}
          <button class="h-more" onclick={() => (showAllShots = !showAllShots)}>
            {showAllShots ? t("Ver menos", "Show less") : t(`Ver más (${heroShots.length - SHOTS_PREVIEW})`, `Show more (${heroShots.length - SHOTS_PREVIEW})`)}
          </button>
        {/if}
      {/if}
    {:else}
      <div class="empty">
        <Tesseract size={200} state="idle" />
        <h1>{t("Todavía no tenés perfiles", "You don't have profiles yet")}</h1>
        <p class="sub">{t("Un perfil es una versión de Minecraft con su propia carpeta de mundos, mods y opciones.", "A profile is a Minecraft version with its own folder of worlds, mods and options.")}</p>
        <button class="h-primary wide" onclick={() => (store.newProfileOpen = true)}>{t("Crear el primero", "Create the first one")}</button>
      </div>
    {/if}
  </div>
</section>

{#if viewer !== null && hero}
  <ShotViewer profileId={hero.id} shots={heroShots} bind:index={viewer} onclose={() => (viewer = null)} onfolder={() => api.openScreenshotsDir(hero.id)} />
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .hero { display: grid; grid-template-columns: 170px 1fr auto; align-items: center; gap: 22px; padding: 6px 0 18px; border-bottom: 1px solid var(--line-soft); }
  .hero-meta { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .hero-meta h1 { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .hero-side { display: flex; align-items: flex-start; gap: 14px; padding-right: 8px; }
  .hero-side > .h-btn { margin-top: 16px; }
  .hero-play { display: flex; flex-direction: column; align-items: center; gap: 8px; min-width: 80px; }
  .hero-play .h-primary, .hero-play .big { width: 64px; height: 64px; }
  .hero-play .h-primary:disabled { opacity: .5; cursor: default; }

  .bar { display: flex; align-items: center; gap: 10px; margin: 18px 0 12px; }
  .bar .h-search { flex: 0 1 300px; padding: 6px 12px; }
  .bar .h-search input { font-size: 12.5px; }
  .small { font-size: 12px; }

  /* Fila horizontal: sin barra de scroll, se mueve con el mouse */
  .strip {
    display: flex; gap: 10px; overflow-x: hidden; overflow-y: visible;
    padding: 4px 2px 8px; margin: -4px -2px 0;
    --fl: 0px; --fr: 0px;
    mask-image: linear-gradient(90deg, transparent 0, #000 var(--fl), #000 calc(100% - var(--fr)), transparent 100%);
  }
  .strip.fade-l { --fl: 48px; }
  .strip.fade-r { --fr: 48px; }
  .inst {
    flex: 0 0 248px;
    position: relative; display: flex; flex-direction: column; gap: 12px; padding: 13px; border-radius: 14px;
    background: rgba(255,255,255,.025); border: 1px solid var(--line-soft);
    transition: background 140ms ease, border-color 140ms ease, transform var(--t-press) ease;
  }
  .inst:hover { background: rgba(255,255,255,.05); border-color: rgba(var(--accent-rgb),.3); transform: translateY(-1px); }
  .inst.sel { background: linear-gradient(180deg, rgba(var(--accent-rgb),.14), rgba(var(--accent-rgb),.05)); border-color: rgba(var(--accent-rgb),.4); box-shadow: var(--shadow-btn); }
  .inst-hit { position: absolute; inset: 0; border-radius: inherit; padding: 0; }
  .inst-top, .inst-foot { position: relative; pointer-events: none; }
  .inst-foot .qplay { pointer-events: auto; }
  .inst-top { display: flex; gap: 11px; align-items: center; min-width: 0; }
  .inst-top > div { min-width: 0; }
  .inst-name { font-size: 13.5px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .inst-foot { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 30px; }
  .inst-foot :global(.h-readout) { font-size: 9px; }
  .inst .qplay { width: 30px; height: 30px; opacity: 0; transition: opacity 140ms ease; }
  .inst:hover .qplay, .inst .qplay:focus-visible { opacity: 1; }
  .inst.add { flex-basis: 160px; align-items: center; justify-content: center; border-style: dashed; color: var(--muted); font-size: 12.5px; font-weight: 600; min-height: 108px; flex-direction: row; gap: 8px; cursor: pointer; }
  .empty-q { padding: 12px 4px; }

  /* Capturas */
  .sec-bar, .shots-bar { margin-top: 22px; }
  .shots { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 10px; }
  .shot { position: relative; padding: 0; border-radius: 12px; overflow: hidden; aspect-ratio: 16 / 9; background: var(--bg-deep); box-shadow: var(--shadow-sunken); transition: transform var(--t-press) ease, box-shadow var(--t-press) ease; }
  .shot:hover { transform: translateY(-1px); box-shadow: 0 8px 20px rgba(0,0,0,.45), 0 0 0 1px rgba(var(--accent-rgb), .45); }
  .shot img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .when { position: absolute; left: 8px; bottom: 6px; font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; color: #fff; text-shadow: 0 1px 4px rgba(0,0,0,.8); opacity: 0; transition: opacity 140ms ease; }
  .shot:hover .when { opacity: 1; }
  .no-shots { display: flex; align-items: center; gap: 12px; padding: 18px 16px; border-radius: 12px; border: 1px dashed var(--line); }
  .no-shots .static { pointer-events: none; }
  .no-shots b { color: var(--text); }
  .h-more { margin-top: 10px; }

  .empty { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; text-align: center; min-height: 100%; padding-bottom: 40px; }
  .empty .sub { max-width: 380px; line-height: 1.5; }
  .empty .h-primary { margin-top: 8px; }
  .packchip { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; padding: 2px 8px; border-radius: var(--r-pill); color: var(--accent-text); background: rgba(var(--accent-rgb), .13); align-self: center; white-space: nowrap; }
  .pv { max-width: 90px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
