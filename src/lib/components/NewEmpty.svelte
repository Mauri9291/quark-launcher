<script lang="ts">
  import Icon from "./Icon.svelte";
  import { api } from "$lib/api";
  import { store } from "$lib/store.svelte";

  // Perfil vacío: el formulario de siempre (nombre, versión, cargador).
  let { onback, onclose }: { onback: () => void; onclose: () => void } = $props();

  let name = $state("");
  let nameTouched = $state(false);
  let version = $state("");
  let kind = $state<"release" | "snapshot" | "old">("release");
  let loader = $state<"vanilla" | "fabric">("vanilla");
  let menuOpen = $state(false);
  let filter = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    store.loadManifest().then(() => {
      if (!version && store.manifest) version = store.manifest.latest_release;
    });
  });
  $effect(() => {
    if (!nameTouched && version) name = `${loader === "fabric" ? "Fabric" : "Vanilla"} ${version}`;
  });

  const versions = $derived(
    (store.manifest?.versions ?? []).filter((v) => {
      const k = v.kind === "release" ? "release" : v.kind === "snapshot" ? "snapshot" : "old";
      return k === kind && (!filter.trim() || v.id.includes(filter.trim()));
    }),
  );

  const close = () => onclose();

  async function create() {
    if (!version || saving) return;
    saving = true;
    error = null;
    try {
      const p = await api.createProfile(name, version, loader);
      await store.refresh();
      close();
      store.open(p.id);
    } catch (e) {
      error = String(e);
    } finally {
      saving = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (menuOpen) menuOpen = false;
      else close();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="m-head">
  <div class="head-l">
    <button class="h-ghost-icon" aria-label="Volver" title="Volver" onclick={onback}><Icon name="back" size={15} /></button>
    <div><span class="h-tag">PERFIL VACÍO</span><h2 id="np-title">{loader === "fabric" ? "Fabric" : "Vanilla"}</h2></div>
  </div>
  <button class="h-ghost-icon" aria-label="Cerrar" onclick={close}><Icon name="close" size={14} /></button>
</div>

<div class="field">
  <span class="lbl">Nombre</span>
  <input class="h-input" bind:value={name} oninput={() => (nameTouched = true)} maxlength="60" />
</div>

<div class="field">
  <span class="lbl">Versión</span>
  <div class="h-select" class:open={menuOpen}>
    <button class="h-select-btn" class:open={menuOpen} onclick={() => (menuOpen = !menuOpen)} aria-haspopup="listbox" aria-expanded={menuOpen}>
      {#if store.manifestError}
        <span class="err">No se pudo leer la lista de Mojang</span>
      {:else if !store.manifest}
        <span class="muted">Cargando versiones…</span>
      {:else}
        <span>{version}{#if version === store.manifest.latest_release}<span class="muted small"> · última</span>{/if}</span>
      {/if}
      <span class="h-select-chev"><Icon name="chev" size={14} /></span>
    </button>
    {#if menuOpen && store.manifest}
      <div class="h-select-menu vmenu" role="listbox">
        <div class="vtop">
          <div class="h-segment">
            <button class="h-segment-btn" class:active={kind === "release"} onclick={() => (kind = "release")}>Versiones</button>
            <button class="h-segment-btn" class:active={kind === "snapshot"} onclick={() => (kind = "snapshot")}>Snapshots</button>
            <button class="h-segment-btn" class:active={kind === "old"} onclick={() => (kind = "old")}>Beta y alfa</button>
          </div>
          <label class="h-search"><Icon name="search" size={13} /><input placeholder="Buscar versión" bind:value={filter} /></label>
        </div>
        <div class="vlist">
          {#each versions as v (v.id)}
            <button class="h-select-opt" class:active={v.id === version} role="option" aria-selected={v.id === version}
              onclick={() => { version = v.id; menuOpen = false; }}>
              <span>{v.id}</span>
              <span class="vdate">{v.release_time.slice(0, 10)}</span>
              {#if v.id === version}<Icon name="check" size={14} />{/if}
            </button>
          {:else}
            <p class="sub pad">Sin versiones que coincidan.</p>
          {/each}
        </div>
      </div>
    {/if}
  </div>
</div>

<div class="field">
  <span class="lbl">Cargador</span>
  <div class="h-segment">
    <button class="h-segment-btn" class:active={loader === "vanilla"} onclick={() => (loader = "vanilla")}>Vanilla</button>
    <button class="h-segment-btn" class:active={loader === "fabric"} onclick={() => (loader = "fabric")}>Fabric</button>
    <button class="h-segment-btn" disabled title="Próximamente">Quilt</button>
    <button class="h-segment-btn" disabled title="Próximamente">Forge</button>
    <button class="h-segment-btn" disabled title="Próximamente">NeoForge</button>
  </div>
</div>

{#if loader === "fabric"}
  <p class="sub hint">Se usa la última versión estable de Fabric para {version || "esa versión"}. Los mods se agregan después desde Explorar.</p>
{/if}

{#if error}<p class="err">{error}</p>{/if}

<div class="m-actions">
  <button class="btn-txt" onclick={close}>Cancelar</button>
  <button class="h-primary wide" disabled={!version || !name.trim() || saving} onclick={create}>{saving ? "Creando…" : "Crear perfil"}</button>
</div>

<style>
  .head-l { display: flex; align-items: center; gap: 10px; }
  .h-select { position: relative; }
  .h-select-btn { width: 100%; }
  .small { font-size: 11px; }
  .err { color: var(--signal-danger-text); font-size: 12px; }
  .vmenu { left: 0; right: 0; top: calc(100% + 6px); display: flex; flex-direction: column; max-height: 330px; padding: 8px; overflow: hidden; }
  .vtop { display: flex; flex-direction: column; gap: 8px; padding-bottom: 8px; border-bottom: 1px solid var(--line-soft); }
  .vtop .h-search { padding: 5px 11px; }
  .vtop .h-search input { font-size: 12px; }
  .vlist { overflow-y: auto; min-height: 0; flex: 1; padding-top: 6px; }
  .vlist .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr auto 16px; gap: 10px; align-items: center; }
  .vdate { font-family: var(--font-hud); font-size: 10px; color: var(--muted); }
  .h-segment-btn:disabled { opacity: .4; cursor: default; }
  .pad { padding: 10px; }
  .hint { margin-top: -6px; }
  .h-primary:disabled { opacity: .5; cursor: default; }
</style>
