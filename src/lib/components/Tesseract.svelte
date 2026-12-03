<script lang="ts">
  import { store } from "$lib/store.svelte";
  // Instrumento de Quark: el teseracto (hipercubo 4D). Cada perfil es una "dimensión" del juego.
  // Muestra el estado real del perfil:
  //  · reposo: aristas grises, quieto, sin glow.
  //  · instalando: las 32 aristas se encienden en orden hasta el % descargado y un arco marca el avance.
  //  · jugando: todo encendido, rota por la 4.ª dimensión y viajan paquetes de luz por las aristas.
  import { onMount } from "svelte";

  let {
    size = 170,
    state = "idle",
    progress = 0,
    energy = 0.5,
  }: { size?: number; state?: "idle" | "installing" | "running"; progress?: number; energy?: number } = $props();

  let canvas: HTMLCanvasElement;

  onMount(() => {
    const ctx = canvas.getContext("2d")!;
    const dpr = Math.min(2, devicePixelRatio || 1);
    canvas.width = size * dpr;
    canvas.height = size * dpr;

    const V: number[][] = [];
    for (let i = 0; i < 16; i++) V.push([i & 1 ? 1 : -1, i & 2 ? 1 : -1, i & 4 ? 1 : -1, i & 8 ? 1 : -1]);
    const E: [number, number][] = [];
    for (let a = 0; a < 16; a++)
      for (let b = a + 1; b < 16; b++) {
        const d = a ^ b;
        if ((d & (d - 1)) === 0) E.push([a, b]);
      }
    // Orden de encendido: cubo interior, exterior y después las uniones.
    E.sort((p, q) => V[p[0]][3] + V[p[1]][3] - (V[q[0]][3] + V[q[1]][3]));
    const rot = (p: number[], i: number, j: number, a: number) => {
      const c = Math.cos(a), s = Math.sin(a), x = p[i], y = p[j];
      p[i] = x * c - y * s;
      p[j] = x * s + y * c;
    };

    // Paquetes de luz: cada uno recorre una arista entera (de `from` a `to`) y al llegar al
    // vértice sigue por una arista vecina al azar, sin volver atrás. Movimiento continuo, sin saltos.
    const neighbors = (v: number) => [1, 2, 4, 8].map((bit) => v ^ bit);
    type Packet = { from: number; to: number; f: number; speed: number };
    const packets: Packet[] = [];
    const spawn = (): Packet => {
      const from = Math.floor(Math.random() * 16);
      const n = neighbors(from);
      return { from, to: n[Math.floor(Math.random() * 4)], f: Math.random(), speed: 0.75 + Math.random() * 0.5 };
    };

    const GREY = [100, 112, 130];
    let col = [...GREY], e = 0, lit = 0, t = 0;
    const reduce = store.reduceMotion;
    let last = performance.now(), raf = 0;

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000) || 0.016;
      last = now;
      const accent = getComputedStyle(document.documentElement).getPropertyValue("--accent-rgb").split(",").map((x) => parseInt(x));
      const active = state !== "idle";
      col = col.map((c, i) => c + ((active ? accent : GREY)[i] - c) * Math.min(1, dt * 4));
      const goalLit = state === "running" ? 1 : state === "installing" ? progress : 0;
      lit += (goalLit - lit) * Math.min(1, dt * 3);
      e += ((state === "running" ? 0.25 + energy * 0.75 : state === "installing" ? 0.12 : 0) - e) * Math.min(1, dt * 4);
      if (!reduce) t += dt * e * 1.1;

      const S = size * dpr;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, S, S);
      ctx.scale(S / 100, S / 100);
      const rgb = col.map(Math.round).join(",");
      const A = (a: number) => `rgba(${rgb},${Math.max(0, Math.min(1, a))})`;

      const halo = ctx.createRadialGradient(50, 50, 4, 50, 50, 50);
      halo.addColorStop(0, A(0.03 + lit * (0.08 + e * 0.18)));
      halo.addColorStop(1, A(0));
      ctx.fillStyle = halo;
      ctx.fillRect(0, 0, 100, 100);

      for (let i = 0; i < 48; i++) {
        const a = (i / 48) * Math.PI * 2, major = i % 6 === 0, r0 = 47, r1 = major ? 43 : 45;
        ctx.strokeStyle = `rgba(255,255,255,${major ? 0.2 : 0.07})`;
        ctx.lineWidth = major ? 0.8 : 0.5;
        ctx.beginPath();
        ctx.moveTo(50 + Math.cos(a) * r0, 50 + Math.sin(a) * r0);
        ctx.lineTo(50 + Math.cos(a) * r1, 50 + Math.sin(a) * r1);
        ctx.stroke();
      }
      if (state === "installing") {
        ctx.strokeStyle = A(0.9);
        ctx.lineWidth = 1.3;
        ctx.beginPath();
        ctx.arc(50, 50, 47, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * lit);
        ctx.stroke();
      }

      const P = V.map((v) => {
        const p = v.slice();
        rot(p, 0, 3, t * 0.9);
        rot(p, 1, 3, t * 0.55);
        rot(p, 2, 3, t * 0.3);
        const k4 = 2.6 / (3.2 - p[3]);
        const q = [p[0] * k4, p[1] * k4, p[2] * k4];
        rot(q, 0, 2, 0.62 + t * 0.12);
        rot(q, 1, 2, -0.42);
        const k3 = 4.4 / (5.4 - q[2]);
        return { x: 50 + q[0] * k3 * 15.5, y: 50 + q[1] * k3 * 15.5, z: q[2], w: p[3] };
      });
      const nLit = lit * E.length;
      E.forEach(([a, b], i) => {
        const on = Math.max(0, Math.min(1, nLit - i));
        const depth = 0.55 + (0.45 * ((P[a].z + P[b].z) / 2 + 1.6)) / 3.2;
        ctx.strokeStyle = `rgba(255,255,255,${0.1 * depth})`;
        ctx.lineWidth = 0.8;
        ctx.beginPath();
        ctx.moveTo(P[a].x, P[a].y);
        ctx.lineTo(P[b].x, P[b].y);
        ctx.stroke();
        if (on > 0) {
          ctx.save();
          if (on > 0.99) {
            ctx.shadowColor = A(0.8);
            ctx.shadowBlur = 3 + e * 4;
          }
          ctx.strokeStyle = A((0.35 + 0.55 * depth) * on);
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.moveTo(P[a].x, P[a].y);
          ctx.lineTo(P[a].x + (P[b].x - P[a].x) * on, P[a].y + (P[b].y - P[a].y) * on);
          ctx.stroke();
          ctx.restore();
        }
      });
      P.forEach((p) => {
        ctx.fillStyle = lit > 0.5 ? A(0.5 + 0.5 * ((p.z + 1.6) / 3.2)) : "rgba(255,255,255,.22)";
        ctx.beginPath();
        ctx.arc(p.x, p.y, 0.9 + (p.w > 0 ? 0.4 : 0), 0, Math.PI * 2);
        ctx.fill();
      });
      if (state === "running" && !reduce) {
        const n = 6 + Math.round(e * 10);
        while (packets.length < n) packets.push(spawn());
        if (packets.length > n) packets.length = n;
        for (const pk of packets) {
          pk.f += dt * (0.5 + e * 1.3) * pk.speed;
          while (pk.f >= 1) {
            // Llegó al vértice: sigue por otra arista que sale de ahí (nunca la misma de vuelta).
            const next = neighbors(pk.to).filter((v) => v !== pk.from);
            pk.from = pk.to;
            pk.to = next[Math.floor(Math.random() * next.length)];
            pk.f -= 1;
          }
          const a = P[pk.from], b = P[pk.to], f = pk.f;
          const x = a.x + (b.x - a.x) * f, y = a.y + (b.y - a.y) * f;
          ctx.save();
          ctx.shadowColor = A(1);
          ctx.shadowBlur = 5;
          ctx.fillStyle = `rgba(255,255,255,${0.6 + 0.4 * Math.sin(Math.PI * f)})`;
          ctx.beginPath();
          ctx.arc(x, y, 1.1, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();
        }
      }
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  });
</script>

<canvas bind:this={canvas} style="width:{size}px;height:{size}px" aria-hidden="true"></canvas>

<style>
  canvas { display: block; flex: none; }
</style>
