<script lang="ts">
  // Vista de frente de una skin en 2D (miniaturas de aspectos). Un canvas 2D por tarjeta: con
  // muchos aspectos, un visor 3D por cada uno pasaría el límite de contextos WebGL.
  let { skin, variant = "classic", scale = 4 }: { skin: string; variant?: "classic" | "slim"; scale?: number } = $props();

  let canvas = $state<HTMLCanvasElement>();
  let failed = $state(false);

  // Cara de frente de cada parte: [x, y, ancho, alto] en la textura → [x, y] en el dibujo (16×32).
  type Part = [number, number, number, number, number, number];
  function parts(slim: boolean, modern: boolean): Part[] {
    const aw = slim ? 3 : 4;
    const base: Part[] = [
      [8, 8, 8, 8, 4, 0], // cabeza
      [20, 20, 8, 12, 4, 8], // torso
      [44, 20, aw, 12, 4 - aw, 8], // brazo derecho (a la izquierda del dibujo)
      [4, 20, 4, 12, 4, 20], // pierna derecha
    ];
    // Lado izquierdo: en las skins 64×64 tiene su propia textura; en las viejas es el derecho espejado.
    base.push(modern ? [36, 52, aw, 12, 12, 8] : [44, 20, aw, 12, 12, 8]);
    base.push(modern ? [20, 52, 4, 12, 8, 20] : [4, 20, 4, 12, 8, 20]);
    const overlay: Part[] = [[40, 8, 8, 8, 4, 0]]; // sombrero
    if (modern) {
      overlay.push([20, 36, 8, 12, 4, 8], [44, 36, aw, 12, 4 - aw, 8], [52, 52, aw, 12, 12, 8], [4, 36, 4, 12, 4, 20], [4, 52, 4, 12, 8, 20]);
    }
    return [...base, ...overlay];
  }

  $effect(() => {
    const c = canvas;
    if (!c) return;
    failed = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const x = c.getContext("2d")!;
      x.imageSmoothingEnabled = false;
      x.clearRect(0, 0, 16, 32);
      const modern = img.height >= 64;
      for (const [sx, sy, w, h, dx, dy] of parts(variant === "slim", modern)) x.drawImage(img, sx, sy, w, h, dx, dy, w, h);
    };
    img.onerror = () => (failed = true);
    img.src = skin;
  });
</script>

<canvas bind:this={canvas} width="16" height="32" class:failed style="width:{16 * scale}px;height:{32 * scale}px"></canvas>

<style>
  canvas { image-rendering: pixelated; display: block; filter: drop-shadow(0 6px 8px rgba(0,0,0,.45)); }
  .failed { opacity: .2; }
</style>
