<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import AccountMenu from "./AccountMenu.svelte";
  import Icon from "./Icon.svelte";
  import { windowControl } from "$lib/api";
  import { store } from "$lib/store.svelte";

  const playing = $derived(store.playingId ? store.profiles.find((p) => p.id === store.playingId) ?? null : null);
  const n = $derived(store.profiles.length);
</script>

<header class="h-titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region><span class="h-led" class:off={!playing}></span>QUARK</div>
  <span class="tb-read" data-tauri-drag-region>
    {n} {n === 1 ? t("PERFIL", "PROFILE") : t("PERFILES", "PROFILES")}{#if playing} · <b>{t("1 JUGANDO", "1 PLAYING")}</b>{/if}
  </span>
  <div class="spacer" data-tauri-drag-region></div>

  {#if store.info?.devOffline && store.account?.status !== "ready"}
    <span class="dev" title={t("Build de desarrollo: mientras no haya una cuenta lista, se juega sin cuenta en un jugador", "Development build: until an account is ready, you play offline in singleplayer")}>{t("SIN CUENTA · DEV", "NO ACCOUNT · DEV")}</span>
  {/if}

  <AccountMenu />

  <div class="wc">
    <button class="h-ghost-icon" aria-label={t("Minimizar", "Minimize")} onclick={() => windowControl("minimize")}><Icon name="min" size={14} /></button>
    <button class="h-ghost-icon" aria-label={t("Maximizar", "Maximize")} onclick={() => windowControl("maximize")}><Icon name="max" size={13} /></button>
    <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={() => windowControl("close")}><Icon name="close" size={14} /></button>
  </div>
</header>

<style>
  .h-titlebar { gap: 10px; }
  .brand { display: flex; align-items: center; gap: 8px; font-family: var(--font-hud); font-size: 11px; letter-spacing: .16em; font-weight: 700; }
  .tb-read { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .08em; color: var(--muted); text-transform: uppercase; }
  .tb-read b { color: var(--accent-text); font-weight: 700; text-shadow: 0 0 10px rgba(var(--accent-rgb), .5); }
  .dev { font-family: var(--font-hud); font-size: 9px; letter-spacing: .08em; color: var(--signal-warn); padding: 3px 8px; border-radius: var(--r-pill); border: 1px solid rgba(245,184,75,.3); background: rgba(245,184,75,.08); }
  .wc { display: flex; gap: 2px; }
  .wc .h-ghost-icon { width: 28px; height: 28px; border-radius: 8px; }
</style>
