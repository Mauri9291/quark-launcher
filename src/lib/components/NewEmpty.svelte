<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import VersionPicker from "./VersionPicker.svelte";
  import { api } from "$lib/api";
  import { LOADER_NAMES, store } from "$lib/store.svelte";

  // Perfil vacío: el formulario de siempre (nombre, versión, cargador).
  let { onback, onclose }: { onback: () => void; onclose: () => void } = $props();

  let name = $state("");
  let nameTouched = $state(false);
  let version = $state("");
  let loader = $state<"vanilla" | "fabric" | "quilt" | "forge" | "neoforge">("vanilla");
  // Versiones de Minecraft que tiene el cargador elegido (null = todas).
  let supported = $state<Set<string> | null>(null);
  let supportedFor = $state("vanilla");
  let supportedError = $state<string | null>(null);
  let menuOpen = $state(false);
  let loaderOpen = $state(false);
  type Loader = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";
  const LOADERS: { id: Loader; sub: () => string }[] = [
    { id: "vanilla", sub: () => t("Sin mods", "No mods") },
    { id: "fabric", sub: () => t("Liviano, el más usado", "Lightweight, the most used") },
    { id: "quilt", sub: () => t("Fork de Fabric, carga sus mods", "Fabric fork, loads its mods") },
    { id: "forge", sub: () => t("El clásico, desde 1.7.10", "The classic, 1.7.10 and up") },
    { id: "neoforge", sub: () => t("Sucesor de Forge, desde 1.20.2", "Forge’s successor, 1.20.2 and up") },
  ];
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    store.loadManifest().then(() => {
      if (!version && store.manifest) version = store.manifest.latest_release;
    });
  });
  $effect(() => {
    if (!nameTouched && version) name = `${LOADER_NAMES[loader]} ${version}`;
  });

  $effect(() => {
    const l = loader;
    supportedError = null;
    if (l === "vanilla" || l === "fabric") {
      supported = null;
      supportedFor = l;
      return;
    }
    api.loaderMcVersions(l)
      .then((list) => {
        if (loader !== l) return;
        supported = list ? new Set(list) : null;
        supportedFor = l;
        // Si la versión elegida no tiene el cargador, se pasa a la más nueva que sí.
        if (supported && !supported.has(version)) {
          const first = (store.manifest?.versions ?? []).find((v) => supported!.has(v.id));
          if (first) version = first.id;
        }
      })
      .catch((e) => {
        if (loader === l) supportedError = String(e);
      });
  });
  const loadingSupported = $derived(supportedFor !== loader && !supportedError);
  const versionOk = $derived(!supported || supported.has(version));

  // Abrir un desplegable cierra el otro.
  $effect(() => {
    if (menuOpen) loaderOpen = false;
  });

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
      if (menuOpen || loaderOpen) menuOpen = loaderOpen = false;
      else close();
    }
  }
</script>

<!-- Un clic afuera cierra los desplegables (regla 12). -->
<svelte:window onkeydown={onKey} onclick={() => (menuOpen = loaderOpen = false)} />

<div class="m-head">
  <div class="head-l">
    <button class="h-ghost-icon" aria-label={t("Volver", "Back")} title={t("Volver", "Back")} onclick={onback}><Icon name="back" size={15} /></button>
    <div><span class="h-tag">{t("PERFIL VACÍO", "EMPTY PROFILE")}</span><h2 id="np-title">{LOADER_NAMES[loader]}</h2></div>
  </div>
  <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={close}><Icon name="close" size={14} /></button>
</div>

<div class="field">
  <span class="lbl">{t("Nombre", "Name")}</span>
  <input class="h-input" bind:value={name} oninput={() => (nameTouched = true)} maxlength="60" />
</div>

<div class="pair">
<div class="field">
  <span class="lbl">{t("Versión", "Version")}</span>
  <VersionPicker bind:value={version} bind:open={menuOpen} {supported} loaderName={LOADER_NAMES[loader]} />
</div>

<div class="field">
  <span class="lbl">{t("Cargador", "Loader")}</span>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="h-select" class:open={loaderOpen} onclick={(e) => e.stopPropagation()}>
    <button class="h-select-btn" class:open={loaderOpen} onclick={() => { loaderOpen = !loaderOpen; menuOpen = false; }} aria-haspopup="listbox" aria-expanded={loaderOpen}>
      <span>{LOADER_NAMES[loader]}</span>
      <span class="h-select-chev"><Icon name="chev" size={14} /></span>
    </button>
    {#if loaderOpen}
      <div class="h-select-menu lmenu" role="listbox">
        {#each LOADERS as l (l.id)}
          <button class="h-select-opt" class:active={l.id === loader} role="option" aria-selected={l.id === loader}
            onclick={() => { loader = l.id; loaderOpen = false; }}>
            <span class="lname">{LOADER_NAMES[l.id]}<span class="lsub">{l.sub()}</span></span>
            {#if l.id === loader}<Icon name="check" size={14} />{/if}
          </button>
        {/each}
      </div>
    {/if}
  </div>
</div>
</div>

{#if loader === "fabric"}
  <p class="sub hint">{t(`Se usa la última versión estable de Fabric para ${version || "esa versión"}. Los mods se agregan después desde Explorar.`, `The latest stable Fabric for ${version || "that version"} is used. Mods are added later from Explore.`)}</p>
{:else if loader !== "vanilla"}
  {@const name = LOADER_NAMES[loader]}
  {#if supportedError}
    <p class="err">{t(`No se pudo leer la lista de versiones de ${name}.`, `Couldn’t read ${name}’s version list.`)}</p>
  {:else if loadingSupported}
    <p class="sub hint">{t(`Buscando qué versiones tienen ${name}…`, `Checking which versions have ${name}…`)}</p>
  {:else if loader === "quilt"}
    <p class="sub hint">{t(`Se usa la última versión estable de Quilt para ${version || "esa versión"}. Quilt carga también los mods de Fabric. Los mods se agregan después desde Explorar.`, `The latest stable Quilt for ${version || "that version"} is used. Quilt also loads Fabric mods. Mods are added later from Explore.`)}</p>
  {:else if loader === "forge"}
    <p class="sub hint">{t(`Se usa la versión recomendada de Forge para ${version || "esa versión"} (desde 1.7.10). La primera vez que se juega, Quark instala Forge: tarda un poco más. Los mods se agregan después desde Explorar.`, `The recommended Forge for ${version || "that version"} is used (1.7.10 and up). The first time you play, Quark installs Forge: it takes a bit longer. Mods are added later from Explore.`)}</p>
  {:else}
    <p class="sub hint">{t(`Se usa la última versión estable de NeoForge para ${version || "esa versión"} (desde 1.20.2). La primera vez que se juega, Quark parchea Minecraft: tarda un poco más. Los mods se agregan después desde Explorar.`, `The latest stable NeoForge for ${version || "that version"} is used (1.20.2 and up). The first time you play, Quark patches Minecraft: it takes a bit longer. Mods are added later from Explore.`)}</p>
  {/if}
{/if}

{#if error}<p class="err">{error}</p>{/if}

<div class="m-actions">
  <button class="btn-txt" onclick={close}>{t("Cancelar", "Cancel")}</button>
  <button class="h-primary wide" disabled={!version || !name.trim() || saving || loadingSupported || !!supportedError || !versionOk} onclick={create}>{saving ? t("Creando…", "Creating…") : t("Crear perfil", "Create profile")}</button>
</div>

<style>
  .head-l { display: flex; align-items: center; gap: 10px; }
  .h-select { position: relative; }
  .h-select-btn { width: 100%; }
  /* Versión y cargador, lado a lado */
  .pair { display: grid; grid-template-columns: 1fr 190px; gap: 12px; }
  .lmenu { left: 0; right: 0; top: calc(100% + 6px); padding: 6px; }
  .lmenu .h-select-opt { width: 100%; display: grid; grid-template-columns: 1fr 16px; gap: 8px; align-items: center; }
  .lname { display: flex; flex-direction: column; gap: 1px; }
  .lsub { font-size: 11px; color: var(--muted); }
  .err { color: var(--signal-danger-text); font-size: 12px; }
  .hint { margin-top: -6px; }
  .h-primary:disabled { opacity: .5; cursor: default; }
</style>
