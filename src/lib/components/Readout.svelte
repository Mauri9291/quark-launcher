<script lang="ts">
  // Lectura de telemetría de un perfil: ETIQUETA ● ESTADO · DATO=valor
  import type { Profile } from "$lib/api";
  import { mb, playedLabel, store } from "$lib/store.svelte";

  let { p, compact = false }: { p: Profile; compact?: boolean } = $props();
  const t = $derived(store.task(p.id));
  // En "loader" (processors de NeoForge) el progreso va por pasos, no por bytes.
  const isLoader = $derived(t.stage === "loader");
  const pct = $derived(
    !t.progress ? 0
    : isLoader ? (t.progress.files_total > 0 ? Math.floor((Math.max(0, t.progress.files_done - 1) / t.progress.files_total) * 100) : 0)
    : t.progress.bytes_total > 0 ? Math.floor((t.progress.bytes_done / t.progress.bytes_total) * 100) : 0,
  );
  const stageLabel = $derived(isLoader ? `INSTALANDO ${p.loader.toUpperCase()}` : t.stage === "extract" ? "PREPARANDO" : t.stage === "meta" || !t.progress ? "CONSULTANDO" : "DESCARGANDO");
</script>

<div class="h-readout">
  {#if t.state === "running"}
    <span>JUEGO <span class="hot">● EN CURSO</span></span>
    {#if !compact}<span>RAM={(p.ramMb / 1024).toFixed(0)} GB</span><span class="dim">{p.loader.toUpperCase()}</span>{/if}
  {:else if t.state === "installing"}
    <span>{stageLabel} <span class="hot">● {pct}%</span></span>
    {#if !compact && t.progress && isLoader}
      <span>PASO {t.progress.files_done}/{t.progress.files_total}</span>
      <span class="dim">PARCHEANDO MINECRAFT</span>
    {:else if !compact && t.progress}
      <span>{t.progress.files_done}/{t.progress.files_total} ARCHIVOS</span>
      <span class="dim">{mb(t.progress.bytes_done)}/{mb(t.progress.bytes_total)} MB · SHA-1</span>
    {/if}
  {:else if t.state === "launching"}
    <span>ABRIENDO <span class="hot">● JAVA</span></span>
  {:else if !p.installed}
    <span>SIN INSTALAR <span class="dim">○</span></span>
    {#if !compact}<span class="dim">SE BAJA AL JUGAR</span>{/if}
  {:else}
    <span>LISTO <span class="dim">○ EN REPOSO</span></span>
    <span class="dim">JUGADO {playedLabel(p.playedSecs)}</span>
  {/if}
</div>

<style>
  .h-readout { justify-content: flex-start; gap: 14px; }
</style>
