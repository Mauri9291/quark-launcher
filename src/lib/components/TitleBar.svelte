<script lang="ts">
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import { windowControl } from "$lib/api";
  import { store } from "$lib/store.svelte";

  const playing = $derived(store.playingId ? store.profiles.find((p) => p.id === store.playingId) ?? null : null);
  const n = $derived(store.profiles.length);
</script>

<header class="h-titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region><span class="h-led" class:off={!playing}></span>QUARK</div>
  <span class="tb-read" data-tauri-drag-region>
    {n} {n === 1 ? "PERFIL" : "PERFILES"}{#if playing} · <b>1 JUGANDO</b>{/if}
  </span>
  <div class="spacer" data-tauri-drag-region></div>

  {#if store.info?.devOffline && store.account?.status !== "ready"}
    <span class="dev" title="Build de desarrollo: mientras no haya una cuenta lista, se juega sin cuenta en un jugador">SIN CUENTA · DEV</span>
  {/if}

  {#if store.account}
    {@const a = store.account}
    <button class="acct" title="Cuenta de Microsoft" onclick={() => (store.view = { name: "account" })}>
      <Face url={a.skinUrl} name={a.mcName ?? a.gamertag} />
      {a.mcName ?? a.gamertag}
      {#if a.status !== "ready"}<span class="h-led {a.status === 'pending_mojang' ? 'warn' : 'danger'}" title={a.status === "pending_mojang" ? "Esperando la aprobación de Mojang" : "Sin Minecraft"}></span>{/if}
    </button>
  {:else}
    <button class="btn-txt login" onclick={() => store.startLogin()}>Iniciar sesión</button>
  {/if}

  <div class="wc">
    <button class="h-ghost-icon" aria-label="Minimizar" onclick={() => windowControl("minimize")}><Icon name="min" size={14} /></button>
    <button class="h-ghost-icon" aria-label="Maximizar" onclick={() => windowControl("maximize")}><Icon name="max" size={13} /></button>
    <button class="h-ghost-icon" aria-label="Cerrar" onclick={() => windowControl("close")}><Icon name="close" size={14} /></button>
  </div>
</header>

<style>
  .h-titlebar { gap: 10px; }
  .brand { display: flex; align-items: center; gap: 8px; font-family: var(--font-hud); font-size: 11px; letter-spacing: .16em; font-weight: 700; }
  .tb-read { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .08em; color: var(--muted); text-transform: uppercase; }
  .tb-read b { color: var(--accent-text); font-weight: 700; text-shadow: 0 0 10px rgba(var(--accent-rgb), .5); }
  .dev { font-family: var(--font-hud); font-size: 9px; letter-spacing: .08em; color: var(--signal-warn); padding: 3px 8px; border-radius: var(--r-pill); border: 1px solid rgba(245,184,75,.3); background: rgba(245,184,75,.08); }
  .acct { display: flex; align-items: center; gap: 7px; padding: 3px 9px 3px 3px; border-radius: var(--r-pill); font-size: 11.5px; font-weight: 600; -webkit-app-region: no-drag; }
  .acct:hover { background: rgba(255,255,255,.06); }
  .acct .h-led { width: 6px; height: 6px; }
  .login { padding: 4px 11px; font-size: 11px; -webkit-app-region: no-drag; }
  .wc { display: flex; gap: 2px; }
  .wc .h-ghost-icon { width: 28px; height: 28px; border-radius: 8px; }
</style>
