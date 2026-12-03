<script lang="ts">
  import { i18n, t } from "$lib/i18n.svelte";
  import { api, type Profile, type ProfileStats } from "$lib/api";
  import { store } from "$lib/store.svelte";

  // Estadísticas del perfil elegido en la biblioteca: lecturas a la izquierda y
  // actividad de los últimos 14 días a la derecha (minutos jugados por día).
  let { p }: { p: Profile } = $props();

  let stats = $state<ProfileStats | null>(null);
  let statsFor = $state<string | null>(null);

  $effect(() => {
    const id = p.id;
    // Al cerrar el juego cambian el tiempo, las sesiones y los mundos.
    if (store.task(id).state !== "stopped") return;
    void p.playedSecs;
    api.profileStats(id).then((s) => {
      if (p.id !== id) return;
      stats = s;
      statsFor = id;
    });
  });

  const DAYS = 14;
  const dayKey = (d: Date) => `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
  const days = $derived.by(() => {
    const out: { date: Date; secs: number }[] = [];
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    for (let i = DAYS - 1; i >= 0; i--) out.push({ date: new Date(today.getTime() - i * 86400000), secs: 0 });
    const idx = new Map(out.map((d, i) => [dayKey(d.date), i]));
    for (const s of stats?.sessions ?? []) {
      const i = idx.get(dayKey(new Date(s.start)));
      if (i !== undefined) out[i].secs += s.secs;
    }
    return out;
  });
  const peak = $derived(Math.max(...days.map((d) => d.secs), 1));
  const recent = $derived(days.reduce((a, d) => a + d.secs, 0));
  const sessions = $derived(stats?.sessions ?? []);
  const longest = $derived(sessions.reduce((m, s) => Math.max(m, s.secs), 0));

  function dur(secs: number): string {
    if (secs < 60) return secs ? "< 1 min" : "0 min";
    const h = Math.floor(secs / 3600);
    const m = Math.round((secs % 3600) / 60);
    if (!h) return `${m} min`;
    return m ? `${h} h ${m} min` : `${h} h`;
  }
  function size(bytes: number): string {
    if (bytes >= 1e9) return `${(bytes / 1073741824).toFixed(1).replace(".", ",")} GB`;
    return `${Math.max(1, Math.round(bytes / 1048576))} MB`;
  }
  const loc = $derived(i18n.lang === "en" ? "en-US" : "es-AR");
  const dayName = (d: Date) => d.toLocaleDateString(loc, { weekday: "short", day: "numeric", month: "short" });
  const created = $derived(new Date(p.createdAt).toLocaleDateString(loc, { day: "numeric", month: "short", year: "numeric" }));
</script>

<div class="stats" class:loading={statsFor !== p.id}>
  <div class="cells">
    <div class="cell"><span class="lbl">{t("Tiempo jugado", "Time played")}</span><span class="val hot">{dur(p.playedSecs)}</span></div>
    <div class="cell"><span class="lbl">{t("Sesiones", "Sessions")}</span><span class="val">{sessions.length || "—"}</span></div>
    <div class="cell"><span class="lbl">{t("Más larga", "Longest")}</span><span class="val">{longest ? dur(longest) : "—"}</span></div>
    <div class="cell"><span class="lbl">{t("Mundos", "Worlds")}</span><span class="val">{stats?.worlds ?? "—"}</span></div>
    {#if p.loader !== "vanilla"}
      <div class="cell"><span class="lbl">Mods</span><span class="val">{stats?.mods ?? "—"}</span></div>
    {/if}
    <div class="cell"><span class="lbl">Packs</span><span class="val">{stats ? stats.resourcePacks + stats.shaderPacks : "—"}</span></div>
    <div class="cell"><span class="lbl">{t("Espacio", "Disk space")}</span><span class="val">{stats ? size(stats.diskBytes) : "—"}</span></div>
    <div class="cell"><span class="lbl">{t("Creado", "Created")}</span><span class="val small">{created}</span></div>
  </div>

  <div class="activity">
    <div class="act-head">
      <span class="lbl">{t("Últimos 14 días", "Last 14 days")}</span>
      <span class="lbl dim">{recent ? dur(recent) : "sin partidas"}</span>
    </div>
    <div class="bars" role="img" aria-label={t("Minutos jugados por día en los últimos 14 días", "Minutes played per day in the last 14 days")}>
      {#each days as d, i (i)}
        <div class="bar" class:today={i === DAYS - 1} title="{dayName(d.date)} · {d.secs ? dur(d.secs) : t('sin jugar', 'not played')}">
          <span class="fill" class:empty={!d.secs} style="height:{d.secs ? Math.max(8, (d.secs / peak) * 100) : 0}%"></span>
        </div>
      {/each}
    </div>
    <div class="axis"><span>{days[0].date.toLocaleDateString(loc, { day: "numeric", month: "short" })}</span><span>{t("Hoy", "Today")}</span></div>
  </div>
</div>

<style>
  .stats { display: grid; grid-template-columns: 1fr 300px; gap: 22px; align-items: stretch; transition: opacity 160ms ease; }
  .stats.loading { opacity: .55; }
  .cells { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); row-gap: 14px; align-content: center; }
  .cell { display: flex; flex-direction: column; gap: 4px; padding: 2px 14px; border-left: 1px solid var(--line-soft); min-width: 0; }
  .cell:nth-child(4n + 1) { border-left: 0; padding-left: 2px; }
  .lbl { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); white-space: nowrap; }
  .lbl.dim { opacity: .75; }
  .val { font-size: 18px; font-weight: 700; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-variant-numeric: tabular-nums; }
  .val.small { font-size: 14px; padding-top: 3px; }
  .val.hot { color: var(--accent-text); text-shadow: 0 0 14px rgba(var(--accent-rgb), .35); }

  .activity { display: flex; flex-direction: column; gap: 8px; padding: 12px 14px 10px; border-radius: 12px; background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .act-head, .axis { display: flex; justify-content: space-between; }
  .axis { font-family: var(--font-hud); font-size: 9px; letter-spacing: .06em; color: var(--muted); text-transform: uppercase; }
  .bars { flex: 1; min-height: 64px; display: grid; grid-template-columns: repeat(14, 1fr); gap: 4px; align-items: end; }
  .bar { height: 100%; display: flex; align-items: flex-end; border-radius: 3px; background: rgba(255,255,255,.03); }
  .fill { width: 100%; border-radius: 3px; background: linear-gradient(180deg, var(--accent), rgba(var(--accent-rgb), .45)); box-shadow: 0 0 8px rgba(var(--accent-rgb), .35); transition: height 300ms ease; }
  .bar.today { background: rgba(var(--accent-rgb), .08); }

  @media (max-width: 900px) {
    .stats { grid-template-columns: 1fr; }
  }
</style>
