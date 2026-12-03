<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { api, customMock, mcIconUrl, type Profile } from "$lib/api";
  import { hueHex, store, tintFor } from "$lib/store.svelte";
  import { onMount } from "svelte";

  // Icono y color del perfil: textura de Minecraft, imagen propia (recortada en cuadrado) o inicial.
  let { p, onclose }: { p: Profile; onclose: () => void } = $props();

  let icons = $state<string[] | null>(null);
  let broken = $state<Set<string>>(new Set());
  let busy = $state(false);
  let file = $state<HTMLInputElement>();
  // 24 tonos de la misma gama (cada 15°) y una barra para cualquier tono intermedio.
  const HUES = Array.from({ length: 24 }, (_, i) => i * 15);
  let hueDraft = $state<number | null>(null);
  const shownHue = $derived(hueDraft ?? p.hue);
  const RAINBOW = `linear-gradient(90deg, ${Array.from({ length: 13 }, (_, i) => hueHex(i * 30)).join(", ")})`;

  onMount(() => {
    api.listMcIcons().then((l) => (icons = l)).catch(() => (icons = []));
  });

  async function apply(run: () => Promise<Profile>) {
    busy = true;
    try {
      await run();
      await store.refresh();
      tintFor(store.profiles.find((x) => x.id === p.id) ?? null);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      busy = false;
    }
  }

  const setIcon = (icon: string | null) => apply(() => api.setProfileIcon(p.id, icon));
  const setHue = async (hue: number) => {
    await apply(() => api.updateProfile(p.id, { hue }));
    hueDraft = null;
  };
  // Mientras se arrastra la barra: vista previa y acento en vivo, se guarda al soltar.
  function dragHue(e: Event) {
    hueDraft = Number((e.currentTarget as HTMLInputElement).value);
    tintFor({ ...p, hue: hueDraft });
  }

  async function upload(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = "";
    if (!f) return;
    const buf = new Uint8Array(await f.arrayBuffer());
    let bin = "";
    for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    if (import.meta.env.DEV) customMock.set(p.id, URL.createObjectURL(f));
    apply(() => api.uploadProfileIcon(p.id, btoa(bin)));
  }

  const onKey = (e: KeyboardEvent) => e.key === "Escape" && onclose();
  const hueDist = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="h-modal ed" role="dialog" aria-modal="true" aria-labelledby="ie-title">
    <div class="m-head">
      <div><span class="h-tag">{t("PERFIL", "PROFILE")}</span><h2 id="ie-title">{t("Icono y color", "Icon and colour")}</h2></div>
      <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
    </div>

    <div class="preview">
      <ProfileIcon p={{ ...p, hue: shownHue }} size={88} />
      <div class="pv-side">
        <div class="pv-name">{p.name}</div>
        <div class="pv-actions">
          <button class="btn-txt" disabled={busy} onclick={() => setIcon("random")}><Icon name="refresh" size={13} />{t("Otro al azar", "Random one")}</button>
          <button class="btn-txt" disabled={busy} onclick={() => file?.click()}><Icon name="image" size={13} />{t("Subir imagen", "Upload image")}</button>
          <button class="btn-txt" disabled={busy || !p.icon} onclick={() => setIcon(null)}>{t("Usar la inicial", "Use the initial")}</button>
        </div>
        <span class="sub small">{t("La imagen se recorta en cuadrado, al centro.", "The image is cropped to a centred square.")}</span>
      </div>
      <input bind:this={file} type="file" accept="image/png,image/jpeg" hidden onchange={upload} />
    </div>

    <span class="lbl">{t("Color", "Colour")}</span>
    <div class="h-swatches">
      {#each HUES as h (h)}
        <button class="h-swatch" class:selected={hueDist(h, shownHue) < 7.5} style="--sw:{hueHex(h)}" aria-label={t(`Tono ${h}`, `Hue ${h}`)} disabled={busy} onclick={() => setHue(h)}></button>
      {/each}
    </div>
    <div class="hue-row">
      <input class="hue" type="range" min="0" max="359" step="1" value={shownHue} style="--rainbow:{RAINBOW};--sw:{hueHex(shownHue)}"
        aria-label={t("Tono libre", "Free hue")} disabled={busy} oninput={dragHue} onchange={() => hueDraft !== null && setHue(hueDraft)} />
      <span class="h-readout"><span class="hot">{shownHue}°</span></span>
    </div>

    <span class="lbl">{t("De Minecraft", "From Minecraft")}</span>
    {#if icons === null}
      <p class="sub small">{t("Buscando texturas…", "Looking for textures…")}</p>
    {:else if icons.length === 0}
      <p class="sub small">{t("Las texturas salen del juego: aparecen cuando haya alguna versión descargada.", "Textures come from the game: they show up once some version is downloaded.")}</p>
    {:else}
      <div class="grid" style="--h:{p.hue}">
        {#each icons.filter((n) => !broken.has(n)) as n (n)}
          <button class="cell" class:on={p.icon === `mc:${n}`} title={n.replaceAll("_", " ")} aria-label={n.replaceAll("_", " ")} disabled={busy} onclick={() => setIcon(`mc:${n}`)}>
            <img src={mcIconUrl(n)} alt="" loading="lazy" onerror={() => (broken = new Set(broken).add(n))} />
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .ed { width: 520px; max-height: calc(100vh - 80px); padding: 20px 22px 22px; display: flex; flex-direction: column; gap: 12px; }
  .m-head { display: flex; justify-content: space-between; align-items: flex-start; }
  .preview { display: flex; gap: 16px; align-items: center; padding: 4px 0 6px; }
  .pv-side { display: flex; flex-direction: column; gap: 8px; min-width: 0; }
  .pv-name { font-weight: 700; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pv-actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .small { font-size: 11.5px; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); margin-top: 4px; }
  .h-swatches { display: grid; grid-template-columns: repeat(12, 24px); gap: 9px 10px; }
  .h-swatch { width: 24px; height: 24px; }
  .hue-row { display: flex; align-items: center; gap: 12px; }
  .hue-row .h-readout { width: 44px; justify-content: flex-end; }
  .hue {
    -webkit-appearance: none; appearance: none; flex: 1; height: 8px; border-radius: var(--r-pill);
    background: var(--rainbow); box-shadow: var(--shadow-sunken); outline: none; cursor: pointer;
  }
  .hue::-webkit-slider-thumb {
    -webkit-appearance: none; appearance: none; width: 16px; height: 16px; border-radius: var(--r-pill);
    background: var(--sw); border: 2px solid #fff; box-shadow: 0 2px 6px rgba(0,0,0,.5);
  }
  .grid {
    display: grid; grid-template-columns: repeat(auto-fill, minmax(42px, 1fr)); gap: 6px;
    overflow-y: auto; min-height: 0; padding: 8px; border-radius: 12px; background: var(--bg-deep); box-shadow: var(--shadow-sunken);
  }
  .cell { aspect-ratio: 1; border-radius: 9px; display: grid; place-items: center; padding: 0; transition: background 120ms ease, box-shadow 120ms ease; }
  .cell:hover { background: rgba(255,255,255,.06); }
  .cell.on { background: linear-gradient(160deg, hsl(var(--h) 60% 44%), hsl(var(--h) 55% 20%)); box-shadow: inset 0 1px 0 rgba(255,255,255,.22), 0 0 0 1.5px rgba(var(--accent-rgb), .7); }
  .cell img { width: 26px; height: 26px; image-rendering: pixelated; pointer-events: none; }
</style>
