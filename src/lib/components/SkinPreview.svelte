<script lang="ts">
  // Preview 3D del personaje (skinview3d, MIT). Arrastrar con el mouse lo gira.
  import { onMount } from "svelte";
  import { IdleAnimation, RunningAnimation, SkinViewer, WalkingAnimation } from "skinview3d";
  import { store } from "$lib/store.svelte";

  export type Anim = "idle" | "walk" | "run" | "spin";

  let {
    skin,
    cape = null,
    variant = "classic",
    animation = "walk",
    width = 260,
    height = 380,
  }: { skin: string; cape?: string | null; variant?: "classic" | "slim"; animation?: Anim; width?: number; height?: number } = $props();

  let canvas = $state<HTMLCanvasElement>();
  // $state.raw: el visor de three.js no tiene que volverse un proxy reactivo.
  let viewer = $state.raw<SkinViewer | null>(null);
  let failed = $state(false);

  onMount(() => {
    const v = new SkinViewer({ canvas: canvas!, width, height, zoom: 0.62, fov: 50 });
    v.controls.enablePan = false;
    v.controls.enableZoom = false;
    viewer = v;
    return () => v.dispose();
  });

  $effect(() => {
    if (!viewer) return;
    viewer.width = width;
    viewer.height = height;
  });

  $effect(() => {
    if (!viewer) return;
    failed = false;
    viewer.loadSkin(skin, { model: variant === "slim" ? "slim" : "default" }).catch(() => (failed = true));
  });

  $effect(() => {
    if (!viewer) return;
    if (cape) viewer.loadCape(cape).catch(() => viewer?.loadCape(null));
    else viewer.loadCape(null);
  });

  $effect(() => {
    if (!viewer) return;
    const still = store.reduceMotion;
    viewer.autoRotate = !still && animation === "spin";
    viewer.autoRotateSpeed = 1.2;
    viewer.animation = still
      ? null
      : animation === "walk"
        ? new WalkingAnimation()
        : animation === "run"
          ? new RunningAnimation()
          : new IdleAnimation();
  });
</script>

<div class="sp" style="width:{width}px;height:{height}px">
  <canvas bind:this={canvas}></canvas>
  {#if failed}<p class="sub err">No se pudo cargar la skin.</p>{/if}
</div>

<style>
  .sp { position: relative; cursor: grab; }
  .sp:active { cursor: grabbing; }
  canvas { display: block; }
  .err { position: absolute; inset: auto 0 12px; text-align: center; font-size: 11.5px; }
</style>
