<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Nuevo perfil en tres caminos: perfil vacío (formulario rápido), modpack o importar de otro
  // launcher (ventanas grandes).
  import Icon from "./Icon.svelte";
  import ImportView from "./ImportView.svelte";
  import NewEmpty from "./NewEmpty.svelte";
  import PackBrowser from "./PackBrowser.svelte";
  import { store } from "$lib/store.svelte";

  let step = $state<"choose" | "empty" | "pack" | "import">("choose");
  const close = () => (store.newProfileOpen = false);
  const back = () => (step = "choose");

  function onKey(e: KeyboardEvent) {
    if (step === "choose" && e.key === "Escape") close();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="h-modal np" class:wide={step === "pack" || step === "import"} class:three={step === "choose"} role="dialog" aria-modal="true" aria-labelledby="np-title">
    {#if step === "choose"}
      <div class="m-head">
        <div><span class="h-tag">{t("NUEVO PERFIL", "NEW PROFILE")}</span><h2 id="np-title">{t("¿Cómo arrancás?", "How do you want to start?")}</h2></div>
        <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={close}><Icon name="close" size={14} /></button>
      </div>
      <div class="paths">
        <button class="path" onclick={() => (step = "empty")}>
          <span class="p-ico empty"><Icon name="cube" size={22} /></span>
          <span class="p-title">{t("Perfil vacío", "Empty profile")}</span>
          <span class="sub">{t("Vanilla, Fabric, Quilt, Forge o NeoForge. Los mods los agregás vos desde Explorar.", "Vanilla, Fabric, Quilt, Forge or NeoForge. You add mods yourself from Explore.")}</span>
        </button>
        <button class="path" onclick={() => (step = "pack")}>
          <span class="p-ico pack"><Icon name="grid" size={22} /></span>
          <span class="p-title">Modpack</span>
          <span class="sub">{t("Un pack armado de Modrinth, con sus mods y su configuración. CurseForge, pronto.", "A ready-made pack from Modrinth, with its mods and settings. CurseForge, soon.")}</span>
        </button>
        <button class="path" onclick={() => (step = "import")}>
          <span class="p-ico import"><Icon name="download" size={22} /></span>
          <span class="p-title">{t("Importar", "Import")}</span>
          <span class="sub">{t("Un perfil de Prism Launcher, la Modrinth App o CurseForge, con sus mods y mundos.", "A profile from Prism Launcher, the Modrinth App or CurseForge, with its mods and worlds.")}</span>
        </button>
      </div>
    {:else if step === "empty"}
      <NewEmpty onback={back} onclose={close} />
    {:else if step === "import"}
      <ImportView onback={back} onclose={close} />
    {:else}
      <PackBrowser onback={back} onclose={close} />
    {/if}
  </div>
</div>

<style>
  .np { width: 520px; padding: 22px; display: flex; flex-direction: column; gap: 16px; transition: width 220ms ease, height 220ms ease; }
  .np.wide { width: min(960px, calc(100vw - 60px)); height: min(660px, calc(100vh - 60px)); padding: 20px 22px; gap: 14px; }
  .np.three { width: min(760px, calc(100vw - 60px)); }
  .paths { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; }
  .path {
    display: flex; flex-direction: column; align-items: flex-start; gap: 8px; padding: 16px; border-radius: 14px; text-align: left;
    background: rgba(255,255,255,.03); border: 1px solid var(--line-soft);
    transition: background 140ms ease, border-color 140ms ease, transform var(--t-press) ease;
  }
  .path:hover { background: linear-gradient(180deg, rgba(var(--accent-rgb),.14), rgba(var(--accent-rgb),.04)); border-color: rgba(var(--accent-rgb),.45); transform: translateY(-1px); }
  .p-ico { width: 44px; height: 44px; border-radius: 12px; display: grid; place-items: center; color: #fff; box-shadow: inset 0 1px 0 rgba(255,255,255,.22), 0 6px 14px rgba(0,0,0,.45); }
  .p-ico.empty { background: linear-gradient(160deg, #5b6478, #1f2533); }
  .p-ico.pack { background: linear-gradient(160deg, rgba(var(--accent-rgb), .95), rgba(var(--accent-rgb), .35)); }
  .p-ico.import { background: linear-gradient(160deg, #3f7a8c, #16303a); }
  .p-title { font-weight: 800; font-size: 15px; }
  .path .sub { font-size: 12px; line-height: 1.45; }
</style>
