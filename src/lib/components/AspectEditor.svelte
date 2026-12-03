<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Nuevo aspecto o editar uno: PNG de la skin, modelo de brazos, capa y nombre, con preview en vivo.
  import Icon from "./Icon.svelte";
  import SkinPreview from "./SkinPreview.svelte";
  import { api, capeUrl, skinUrl, type Aspect, type Cape } from "$lib/api";
  import { untrack } from "svelte";

  let {
    accountId,
    capes,
    aspect = null,
    onclose,
    onsaved,
  }: { accountId: string; capes: Cape[]; aspect?: Aspect | null; onclose: () => void; onsaved: () => void } = $props();

  // Valores iniciales: el editor se abre de nuevo para cada aspecto.
  let name = $state(untrack(() => aspect?.name ?? ""));
  let variant = $state<"classic" | "slim">(untrack(() => aspect?.variant ?? "classic"));
  let capeId = $state<string | null>(untrack(() => aspect?.capeId ?? null));
  /** PNG nuevo en base64 (sin el prefijo data:). */
  let data = $state<string | null>(null);
  let localUrl = $state<string | null>(null);
  let error = $state<string | null>(null);
  let saving = $state(false);
  let fileInput = $state<HTMLInputElement>();

  const previewSkin = $derived(localUrl ?? (aspect ? skinUrl(accountId, aspect.skin) : null));
  const canSave = $derived(!!name.trim() && (!!aspect || !!data) && !saving);

  async function pick(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = "";
    if (!f) return;
    error = null;
    if (f.size > 256 * 1024) return (error = t("La skin pesa más de 256 KB: no parece una skin de Minecraft.", "The skin is over 256 KB: it doesn’t look like a Minecraft skin."));
    const url = await new Promise<string>((ok, bad) => {
      const r = new FileReader();
      r.onload = () => ok(String(r.result));
      r.onerror = () => bad(r.error);
      r.readAsDataURL(f);
    });
    if (!url.startsWith("data:image/png")) return (error = t("La skin tiene que ser un PNG.", "The skin has to be a PNG."));
    // Medidas antes de mandarla (Rust lo vuelve a revisar).
    const dims = await new Promise<[number, number]>((ok) => {
      const img = new Image();
      img.onload = () => ok([img.width, img.height]);
      img.onerror = () => ok([0, 0]);
      img.src = url;
    });
    if (!(dims[0] === 64 && (dims[1] === 64 || dims[1] === 32))) return (error = t(`Una skin mide 64×64 (o 64×32 las viejas) y esta mide ${dims[0]}×${dims[1]}.`, `A skin is 64×64 (or 64×32 for old ones) and this one is ${dims[0]}×${dims[1]}.`));
    localUrl = url;
    data = url.slice(url.indexOf(",") + 1);
    if (!name.trim()) name = f.name.replace(/\.png$/i, "").slice(0, 40);
  }

  async function save() {
    if (!canSave) return;
    saving = true;
    error = null;
    try {
      if (aspect) {
        await api.aspectUpdate(accountId, aspect.id, {
          name: name.trim(),
          variant,
          ...(capeId ? { capeId } : { clearCape: true }),
          ...(data ? { data } : {}),
        });
      } else {
        await api.aspectCreate(accountId, { name: name.trim(), data: data!, variant, capeId });
      }
      onsaved();
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape" && !saving) onclose();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && !saving && onclose()}>
  <div class="h-modal ed" role="dialog" aria-modal="true" aria-labelledby="asp-title">
    <div class="m-head">
      <div><span class="h-tag">{aspect ? t("EDITAR ASPECTO", "EDIT ASPECT") : t("NUEVO ASPECTO", "NEW ASPECT")}</span><h2 id="asp-title">{name.trim() || t("Sin nombre", "Untitled")}</h2></div>
      <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
    </div>

    <div class="body">
      <div class="stage">
        {#if previewSkin}
          <SkinPreview skin={previewSkin} cape={capeId ? capeUrl(accountId, capeId) : null} {variant} animation="idle" width={200} height={290} />
        {:else}
          <button class="pick-big" onclick={() => fileInput?.click()}>
            <Icon name="image" size={26} />
            <span>{t("Elegí el PNG de la skin", "Pick the skin PNG")}</span>
            <span class="sub">{t("64×64 o 64×32", "64×64 or 64×32")}</span>
          </button>
        {/if}
      </div>

      <div class="form">
        <div class="field">
          <span class="lbl">Skin</span>
          <div class="row">
            <button class="btn-txt" onclick={() => fileInput?.click()}><Icon name="image" size={13} />{previewSkin ? t("Cambiar PNG", "Change PNG") : t("Elegir PNG", "Pick PNG")}</button>
            {#if data}<span class="sub">{t("PNG nuevo listo", "New PNG ready")}</span>{/if}
          </div>
          <input bind:this={fileInput} type="file" accept="image/png" hidden onchange={pick} />
        </div>
        <div class="field">
          <span class="lbl">{t("Nombre", "Name")}</span>
          <input class="h-input" bind:value={name} maxlength="40" placeholder={t("Por ejemplo: Invierno", "For example: Winter")} />
        </div>
        <div class="field">
          <span class="lbl">{t("Brazos", "Arms")}</span>
          <div class="h-segment">
            <button class="h-segment-btn" class:active={variant === "classic"} onclick={() => (variant = "classic")}>{t("Clásicos", "Classic")}</button>
            <button class="h-segment-btn" class:active={variant === "slim"} onclick={() => (variant = "slim")}>{t("Finitos", "Slim")}</button>
          </div>
        </div>
        <div class="field">
          <span class="lbl">{t("Capa", "Cape")}</span>
          <div class="capes">
            <button class="cape" class:on={capeId === null} onclick={() => (capeId = null)}>
              <span class="cimg none"><Icon name="close" size={12} /></span><span>{t("Sin capa", "No cape")}</span>
              {#if capeId === null}<Icon name="check" size={13} />{/if}
            </button>
            {#each capes as c (c.id)}
              <button class="cape" class:on={capeId === c.id} onclick={() => (capeId = c.id)}>
                <span class="cimg" style="background-image:url('{capeUrl(accountId, c.id)}')"></span><span>{c.alias}</span>
                {#if capeId === c.id}<Icon name="check" size={13} />{/if}
              </button>
            {/each}
          </div>
          {#if !capes.length}<p class="sub small">{t("Esta cuenta no tiene capas (o no se pudieron consultar).", "This account has no capes (or they couldn’t be checked).")}</p>{/if}
        </div>
      </div>
    </div>

    {#if error}<p class="err">{error}</p>{/if}

    <div class="m-actions">
      <button class="btn-txt" onclick={onclose} disabled={saving}>{t("Cancelar", "Cancel")}</button>
      <button class="h-primary wide" disabled={!canSave} onclick={save}>{saving ? t("Guardando…", "Saving…") : t("Guardar", "Save")}</button>
    </div>
  </div>
</div>

<style>
  .ed { width: min(640px, calc(100vw - 60px)); padding: 20px 22px; display: flex; flex-direction: column; gap: 14px; }
  .m-head { display: flex; justify-content: space-between; align-items: flex-start; }
  .body { display: grid; grid-template-columns: 220px 1fr; gap: 20px; min-height: 0; }
  .stage { height: 300px; border-radius: 14px; background: radial-gradient(circle at 50% 35%, rgba(var(--accent-rgb), .16), var(--bg-deep) 70%); box-shadow: var(--shadow-sunken); display: grid; place-items: center; overflow: hidden; }
  .pick-big { display: flex; flex-direction: column; align-items: center; gap: 6px; color: var(--muted); padding: 20px; border-radius: 12px; border: 1px dashed rgba(255,255,255,.2); }
  .pick-big:hover { color: var(--text); border-color: rgba(var(--accent-rgb), .6); }
  .form { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .field { display: flex; flex-direction: column; gap: 6px; }
  .lbl { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .1em; color: var(--muted); text-transform: uppercase; }
  .row { display: flex; align-items: center; gap: 10px; }
  .capes { display: flex; flex-direction: column; gap: 2px; padding: 4px; max-height: 150px; overflow-y: auto; border-radius: var(--r-md); background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .cape { display: grid; grid-template-columns: 22px 1fr 14px; align-items: center; gap: 10px; padding: 5px 8px; border-radius: var(--r-sm); font-size: 12.5px; text-align: left; }
  .cape:hover { background: rgba(255,255,255,.06); }
  .cape.on { color: var(--accent-text); }
  /* Frente de la capa: 10×16 px de la textura (x 1, y 1), agrandado y pixelado */
  .cimg { width: 15px; height: 24px; border-radius: 3px; background-size: 96px 48px; background-position: -1.5px -1.5px; image-rendering: pixelated; box-shadow: 0 0 0 1px rgba(255,255,255,.1); }
  .cimg.none { display: grid; place-items: center; background: rgba(255,255,255,.04); color: var(--muted); }
  .small { font-size: 11.5px; margin: 0; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; margin: 0; }
  .m-actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
