<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import { onMount } from "svelte";
  import TitleBar from "$lib/components/TitleBar.svelte";
  import Rail from "$lib/components/Rail.svelte";
  import Library from "$lib/components/Library.svelte";
  import ProfileView from "$lib/components/ProfileView.svelte";
  import NewProfile from "$lib/components/NewProfile.svelte";
  import SettingsView from "$lib/components/SettingsView.svelte";
  import PlayerView from "$lib/components/PlayerView.svelte";
  import Explore from "$lib/components/Explore.svelte";
  import LoginModal from "$lib/components/LoginModal.svelte";
  import Icon from "$lib/components/Icon.svelte";
  import { store, tintFor } from "$lib/store.svelte";

  let ready = $state(false);
  let fatal = $state<string | null>(null);

  onMount(() => {
    store.init().then(() => (ready = true)).catch((e) => (fatal = String(e)));

    // Sin menú del navegador, salvo en campos de texto y en el registro (regla 13).
    const ctx = (e: MouseEvent) => {
      if (!(e.target as Element).closest("input, textarea, .selectable")) e.preventDefault();
    };
    // Barras de desplazamiento solo en uso (§14).
    const timers = new WeakMap<Element, ReturnType<typeof setTimeout>>();
    const scroll = (e: Event) => {
      const el = e.target;
      if (!(el instanceof Element)) return;
      el.classList.add("is-scrolling");
      clearTimeout(timers.get(el));
      timers.set(el, setTimeout(() => el.classList.remove("is-scrolling"), 900));
    };
    document.addEventListener("contextmenu", ctx);
    document.addEventListener("scroll", scroll, true);
    return () => {
      document.removeEventListener("contextmenu", ctx);
      document.removeEventListener("scroll", scroll, true);
    };
  });

  // El acento sigue al perfil abierto (o al último jugado en la biblioteca).
  $effect(() => {
    tintFor(store.current);
  });

  const profile = $derived(store.view.name === "profile" ? store.current : null);
</script>

<div class="app">
  <div class="h-ambient-glow"></div>
  <div class="h-scrim"></div>

  <TitleBar />

  <div class="body">
    <Rail />
    {#if fatal}
      <div class="center"><p class="sub">{t("No se pudo iniciar", "Could not start")}: {fatal}</p></div>
    {:else if !ready}
      <div class="center"></div>
    {:else if store.view.name === "explore"}
      {#key `${store.view.profileId}:${store.view.kind}`}<Explore initialProfile={store.view.profileId} initialKind={store.view.kind} />{/key}
    {:else if store.view.name === "player"}
      <PlayerView />
    {:else if store.view.name === "settings"}
      <SettingsView />
    {:else if profile}
      {#key profile.id}<ProfileView p={profile} />{/key}
    {:else}
      <Library />
    {/if}
  </div>

  {#if store.banner}
    <div class="h-banner {store.banner.kind}" role="alert">
      <span class="bico"><Icon name="warn" size={16} /></span>
      <div class="h-banner-copy">
        <strong>{store.banner.kind === "danger" ? t("Algo salió mal", "Something went wrong") : t("Atención", "Heads up")}</strong>
        <span class="selectable">{store.banner.text}</span>
      </div>
      <div class="h-banner-actions">
        {#if store.banner.action}
          <button class="h-banner-btn" onclick={async () => {
            // Guardar la acción antes de cerrar el aviso (al cerrarlo, store.banner queda en null).
            const run = store.banner?.action?.run;
            store.banner = null;
            await run?.();
          }}>{store.banner.action.label}</button>
        {/if}
        <button class="h-banner-btn" onclick={() => (store.banner = null)}>{store.banner.action ? t("Dejarla así", "Keep it") : t("Entendido", "Got it")}</button>
      </div>
    </div>
  {/if}

  {#if store.newProfileOpen}<NewProfile />{/if}
  {#if store.login}<LoginModal />{/if}
</div>

<style>
  .body { display: grid; grid-template-columns: 62px 1fr; grid-template-rows: minmax(0, 1fr); min-height: 0; }
  .center { display: grid; place-items: center; }
  .h-banner { left: 50%; right: auto; transform: translateX(-50%); width: min(620px, calc(100% - 40px)); }
  .h-banner.warn .bico { color: #fde68a; }
  .h-banner.danger .bico { color: var(--signal-danger-text); }
  .selectable { user-select: text; }
</style>
