<script lang="ts">
  import { i18n, t } from "$lib/i18n.svelte";
  // Captura en grande, dentro de la ventana. ← / → para pasar, Esc o clic afuera para cerrar.
  // Con `images` muestra cualquier lista de imágenes (galería de un modpack) sin "Abrir carpeta".
  import Icon from "./Icon.svelte";
  import { shotUrl, type Shot } from "$lib/api";

  let {
    profileId = "",
    shots = [],
    images,
    index = $bindable(),
    onclose,
    onfolder,
  }: {
    profileId?: string;
    shots?: Shot[];
    images?: { url: string; label?: string }[];
    index: number;
    onclose: () => void;
    onfolder?: () => void;
  } = $props();

  const fmt = (ms: number) => new Date(ms).toLocaleString(i18n.lang === "en" ? "en-US" : "es-AR", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
  const list = $derived(images ?? shots.map((s) => ({ url: shotUrl("full", profileId, s.name), label: fmt(s.taken) })));
  const shot = $derived(list[index]);
  const when = $derived(shot?.label ?? "");

  function go(d: number) {
    index = (index + d + list.length) % list.length;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
    else if (e.key === "ArrowRight") go(1);
    else if (e.key === "ArrowLeft") go(-1);
  }
</script>

<svelte:window onkeydown={onKey} />

{#if shot}
  <div class="h-modal-back viewer" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
    <div class="frame" role="dialog" aria-modal="true" aria-label={when || t("Imagen", "Image")}>
      <img src={shot.url} alt={when} />
      <div class="info">
        <span class="h-readout"><span class="hot">{String(index + 1).padStart(2, "0")}</span><span class="dim">/ {String(list.length).padStart(2, "0")}</span></span>
        <span class="name">{when}</span>
        <span class="spacer"></span>
        {#if onfolder}<button class="btn-txt" onclick={onfolder}><Icon name="folder" size={13} />{t("Abrir carpeta", "Open folder")}</button>{/if}
        <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
      </div>
    </div>
    {#if list.length > 1}
      <button class="h-btn nav prev" aria-label={t("Anterior", "Previous")} onclick={() => go(-1)}><Icon name="back" size={18} /></button>
      <button class="h-btn nav next" aria-label={t("Siguiente", "Next")} onclick={() => go(1)}><span class="flip"><Icon name="back" size={18} /></span></button>
    {/if}
  </div>
{/if}

<style>
  .viewer { z-index: 40; background: rgba(3, 5, 9, 0.86); }
  .frame { display: flex; flex-direction: column; gap: 10px; max-width: calc(100% - 140px); max-height: calc(100% - 60px); }
  img { display: block; max-width: 100%; max-height: calc(100vh - 140px); object-fit: contain; border-radius: 12px; box-shadow: 0 20px 50px rgba(0,0,0,.6), 0 0 0 1px rgba(255,255,255,.08); background: #000; image-rendering: auto; }
  .info { display: flex; align-items: center; gap: 12px; }
  .name { font-size: 12px; color: var(--muted); }
  .spacer { flex: 1; }
  .info .h-ghost-icon { width: 30px; height: 30px; border-radius: 9px; }
  /* Sin transform propio: .h-btn usa transform para el hover y el press */
  .nav { position: absolute; top: calc(50% - 21px); width: 42px; height: 42px; }
  .prev { left: 22px; }
  .next { right: 22px; }
  .flip { display: grid; place-items: center; transform: scaleX(-1); }
</style>
