<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import { store } from "$lib/store.svelte";

  // Selector de versión de Minecraft (h-select): pestañas Versiones / Snapshots / Beta y alfa,
  // buscador y filtro por las versiones que tiene el cargador. Lo usan Nuevo perfil y Ajustes del
  // perfil (cambiar versión). `current`: la versión del perfil, marcada y sin poder elegirla.
  let {
    value = $bindable(""),
    open = $bindable(false),
    supported = null,
    loaderName = "",
    current,
    onpick,
  }: {
    value?: string;
    open?: boolean;
    supported?: Set<string> | null;
    loaderName?: string;
    current?: string;
    onpick?: (v: string) => void;
  } = $props();

  let kind = $state<"release" | "snapshot" | "old">("release");
  let filter = $state("");

  const versions = $derived(
    (store.manifest?.versions ?? []).filter((v) => {
      const k = v.kind === "release" ? "release" : v.kind === "snapshot" ? "snapshot" : "old";
      return k === kind && (!supported || supported.has(v.id)) && (!filter.trim() || v.id.includes(filter.trim()));
    }),
  );

  function pick(id: string) {
    if (id === current) return;
    value = id;
    open = false;
    onpick?.(id);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="h-select" class:open onclick={(e) => e.stopPropagation()}>
  <button class="h-select-btn" class:open onclick={() => (open = !open)} aria-haspopup="listbox" aria-expanded={open}>
    {#if store.manifestError}
      <span class="err">{t("No se pudo leer la lista de Mojang", "Couldn’t read Mojang’s list")}</span>
    {:else if !store.manifest}
      <span class="muted">{t("Cargando versiones…", "Loading versions…")}</span>
    {:else if !value}
      <span class="muted">{t("Elegí una versión", "Pick a version")}</span>
    {:else}
      <span>{value}{#if value === store.manifest.latest_release}<span class="muted small"> · {t("última", "latest")}</span>{/if}{#if value === current}<span class="muted small"> · {t("actual", "current")}</span>{/if}</span>
    {/if}
    <span class="h-select-chev"><Icon name="chev" size={14} /></span>
  </button>
  {#if open && store.manifest}
    <div class="h-select-menu vmenu" role="listbox">
      <div class="vtop">
        <div class="h-segment">
          <button class="h-segment-btn" class:active={kind === "release"} onclick={() => (kind = "release")}>{t("Versiones", "Releases")}</button>
          <button class="h-segment-btn" class:active={kind === "snapshot"} onclick={() => (kind = "snapshot")}>Snapshots</button>
          <button class="h-segment-btn" class:active={kind === "old"} onclick={() => (kind = "old")}>{t("Beta y alfa", "Beta and alpha")}</button>
        </div>
        <label class="h-search"><Icon name="search" size={13} /><input placeholder={t("Buscar versión", "Search version")} bind:value={filter} /></label>
      </div>
      <div class="vlist">
        {#each versions as v (v.id)}
          <button class="h-select-opt" class:active={v.id === value} class:cur={v.id === current} role="option" aria-selected={v.id === value} disabled={v.id === current}
            onclick={() => pick(v.id)}>
            <span>{v.id}{#if v.id === current}<span class="muted small"> · {t("actual", "current")}</span>{/if}</span>
            <span class="vdate">{v.release_time.slice(0, 10)}</span>
            {#if v.id === value}<Icon name="check" size={14} />{/if}
          </button>
        {:else}
          <p class="sub pad">{supported ? t(`${loaderName} no tiene versiones que coincidan.`, `${loaderName} has no matching versions.`) : t("Sin versiones que coincidan.", "No matching versions.")}</p>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .h-select { position: relative; }
  .h-select-btn { width: 100%; }
  .small { font-size: 11px; }
  .err { color: var(--signal-danger-text); font-size: 12px; }
  .vmenu { left: 0; right: 0; top: calc(100% + 6px); display: flex; flex-direction: column; max-height: 330px; padding: 8px; overflow: hidden; z-index: 20; }
  .vtop { display: flex; flex-direction: column; gap: 8px; padding-bottom: 8px; border-bottom: 1px solid var(--line-soft); }
  .vtop .h-search { padding: 5px 11px; }
  .vtop .h-search input { font-size: 12px; }
  .vlist { overflow-y: auto; min-height: 0; flex: 1; padding-top: 6px; }
  .vlist .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr auto 16px; gap: 10px; align-items: center; }
  .vlist .cur { opacity: .55; cursor: default; }
  .vdate { font-family: var(--font-hud); font-size: 10px; color: var(--muted); }
  .pad { padding: 10px; }
</style>
