<script lang="ts">
  // Cara del skin (8×8 de la cabeza + capa del sombrero). Sin skin: inicial con el acento.
  let { url, name, size = 22 }: { url: string | null; name: string; size?: number } = $props();
  let canvas = $state<HTMLCanvasElement>();
  let failed = $state(false);

  $effect(() => {
    failed = false;
    if (!url || !canvas) return;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const ctx = canvas!.getContext("2d")!;
      ctx.imageSmoothingEnabled = false;
      ctx.clearRect(0, 0, 8, 8);
      ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
      ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
    };
    img.onerror = () => (failed = true);
    img.src = url;
  });
</script>

{#if url && !failed}
  <canvas bind:this={canvas} width="8" height="8" class="face" style="--s:{size}px"></canvas>
{:else}
  <span class="face letter" style="--s:{size}px">{name[0]?.toUpperCase() ?? "?"}</span>
{/if}

<style>
  .face { width: var(--s); height: var(--s); border-radius: calc(var(--s) * .27); flex: none; image-rendering: pixelated; box-shadow: inset 0 0 0 1px rgba(255,255,255,.12); display: block; }
  .letter { display: grid; place-items: center; font-weight: 800; font-size: calc(var(--s) * .5); color: var(--accent-contrast); background: var(--accent); }
</style>
