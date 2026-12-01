<script lang="ts">
  import { iconUrl, type Profile } from "$lib/api";
  import { store } from "$lib/store.svelte";

  // Icono cuadrado del perfil: textura de Minecraft sobre el tono del perfil, imagen propia
  // ocupando todo el cuadro, o la inicial del nombre si no hay (o no carga) ninguna.
  let { p, size = 44, radius }: { p: Pick<Profile, "id" | "name" | "hue" | "icon">; size?: number; radius?: number } = $props();

  const url = $derived(iconUrl(p));
  // Una falla vale hasta la próxima instalación terminada: en una carpeta de datos nueva la
  // textura no existe hasta que baja el primer client.jar, y antes quedaba la inicial para siempre.
  const key = $derived(`${url}#${store.iconEpoch}`);
  let failed = $state<string | null>(null);
  const show = $derived(url && failed !== key);
  const custom = $derived(p.icon?.startsWith("custom:") ?? false);
</script>

<div class="pico" class:custom={show && custom} style="--s:{size}px;--h:{p.hue}{radius !== undefined ? `;border-radius:${radius}px` : ''}">
  {#if show}
    {#key key}<img src={url} alt="" draggable="false" onerror={() => (failed = key)} />{/key}
  {:else}
    {p.name[0]?.toUpperCase()}
  {/if}
</div>

<style>
  .pico { overflow: hidden; position: relative; }
  img { width: 62%; height: 62%; object-fit: contain; image-rendering: pixelated; filter: drop-shadow(0 2px 3px rgba(0,0,0,.45)); pointer-events: none; }
  .custom img { width: 100%; height: 100%; object-fit: cover; filter: none; image-rendering: auto; }
  /* Imagen propia: sin el degradé atrás, solo el brillo de arriba */
  .custom::after { content: ""; position: absolute; inset: 0; border-radius: inherit; box-shadow: inset 0 1px 0 rgba(255,255,255,.22), inset 0 0 0 1px rgba(255,255,255,.06); pointer-events: none; }
</style>
