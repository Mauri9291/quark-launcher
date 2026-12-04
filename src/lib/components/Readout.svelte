<script lang="ts">
  import { t as tr } from "$lib/i18n.svelte";
  // Lectura de telemetría de un perfil: ETIQUETA ● ESTADO · DATO=valor
  import type { Profile } from "$lib/api";
  import { mb, playedLabel, store } from "$lib/store.svelte";

  let { p, compact = false }: { p: Profile; compact?: boolean } = $props();
  const t = $derived(store.task(p.id));
  // En "loader" (processors de Forge y NeoForge) el progreso va por pasos, no por bytes.
  const isLoader = $derived(t.stage === "loader");
  // Cambio de versión: copiar mundos, bajar mods, aplicar (por pasos).
  const isVersion = $derived(!!t.stage && ["vbackup", "vdownload", "vcommit"].includes(t.stage));
  const pct = $derived(
    !t.progress ? 0
    : isVersion ? (t.progress.files_total > 0 ? Math.floor((t.progress.files_done / t.progress.files_total) * 100) : 0)
    : isLoader ? (t.progress.files_total > 0 ? Math.floor((Math.max(0, t.progress.files_done - 1) / t.progress.files_total) * 100) : 0)
    : t.progress.bytes_total > 0 ? Math.floor((t.progress.bytes_done / t.progress.bytes_total) * 100) : 0,
  );
  const stageLabel = $derived(t.stage === "vbackup" ? tr("COPIANDO MUNDOS", "BACKING UP WORLDS") : t.stage === "vdownload" ? tr("BAJANDO MODS", "DOWNLOADING MODS") : t.stage === "vcommit" ? tr("CAMBIANDO VERSIÓN", "CHANGING VERSION") : isLoader ? `${tr("INSTALANDO", "INSTALLING")} ${p.loader.toUpperCase()}` : t.stage === "pack" ? tr("DESCARGANDO MODPACK", "DOWNLOADING MODPACK") : t.stage === "import" ? tr("IMPORTANDO", "IMPORTING") : t.stage === "extract" ? tr("PREPARANDO", "PREPARING") : t.stage === "meta" || !t.progress ? tr("CONSULTANDO", "CHECKING") : tr("DESCARGANDO", "DOWNLOADING"));
</script>

<div class="h-readout">
  {#if t.state === "running"}
    <span>{tr("JUEGO", "GAME")} <span class="hot">● {tr("EN CURSO", "RUNNING")}</span></span>
    {#if !compact}<span>RAM={(p.ramMb / 1024).toFixed(0)} GB</span><span class="dim">{p.loader.toUpperCase()}</span>{/if}
  {:else if t.state === "installing"}
    <span>{stageLabel} <span class="hot">● {pct}%</span></span>
    {#if !compact && t.progress && isVersion}
      <span>{t.progress.files_done}/{t.progress.files_total}</span>
    {:else if !compact && t.progress && isLoader}
      <span>{tr("PASO", "STEP")} {t.progress.files_done}/{t.progress.files_total}</span>
      <span class="dim">{tr("PARCHEANDO MINECRAFT", "PATCHING MINECRAFT")}</span>
    {:else if !compact && t.progress}
      <span>{t.progress.files_done}/{t.progress.files_total} {tr("ARCHIVOS", "FILES")}</span>
      <span class="dim">{mb(t.progress.bytes_done)}/{mb(t.progress.bytes_total)} MB{#if t.speed !== undefined && t.progress.bytes_done < t.progress.bytes_total} · {(t.speed / 1048576).toFixed(1)} MB/S{/if}</span>
    {/if}
  {:else if t.state === "launching"}
    <span>{tr("ABRIENDO", "STARTING")} <span class="hot">● JAVA</span></span>
  {:else if !p.installed}
    <span>{tr("SIN INSTALAR", "NOT INSTALLED")} <span class="dim">○</span></span>
    {#if !compact}<span class="dim">{tr("SE BAJA AL JUGAR", "DOWNLOADS ON PLAY")}</span>{/if}
  {:else}
    <span>{tr("LISTO", "READY")} <span class="dim">○ {tr("EN REPOSO", "IDLE")}</span></span>
    <span class="dim">{tr("JUGADO", "PLAYED")} {playedLabel(p.playedSecs)}</span>
  {/if}
</div>

<style>
  .h-readout { justify-content: flex-start; gap: 14px; }
</style>
