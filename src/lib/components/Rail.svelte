<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { store } from "$lib/store.svelte";

  // Todos los perfiles, el último jugado primero (los nunca jugados, por creación). Si no entran,
  // la lista se desplaza; Ajustes queda fijo abajo.
  const quick = $derived(store.profiles);
  const at = $derived(store.view.name === "profile" ? store.view.id : null);
</script>

<nav class="rail">
  <!-- Tu personaje: la cara de la cuenta activa; sin cuenta, el lugar para iniciar sesión -->
  {#if store.account}
    {@const a = store.account}
    <button
      class="head"
      class:on={store.view.name === "player"}
      title={a.mcName ?? a.gamertag}
      aria-label={t("Tu personaje", "Your character")}
      onclick={() => (store.view = { name: "player" })}>
      <Face url={a.skinUrl} name={a.mcName ?? a.gamertag} size={38} />
      {#if a.status !== "ready"}<span class="h-led {a.status === 'pending_mojang' ? 'warn' : 'danger'}"></span>{/if}
    </button>
  {:else}
    <button class="head empty" class:on={store.view.name === "player"} title={t("Iniciar sesión", "Sign in")} aria-label={t("Iniciar sesión", "Sign in")} onclick={() => (store.view = { name: "player" })}>
      <Icon name="plus" size={16} />
    </button>
  {/if}
  <div class="rail-sep"></div>
  <button class="h-ghost-icon" class:active={store.view.name === "library"} title={t("Biblioteca", "Library")} aria-label={t("Biblioteca", "Library")} onclick={() => (store.view = { name: "library" })}>
    <Icon name="grid" size={19} />
  </button>
  <button class="h-ghost-icon" class:active={store.view.name === "explore"} title={t("Explorar mods y packs", "Explore mods and packs")} aria-label={t("Explorar", "Explore")} onclick={() => (store.view = { name: "explore" })}>
    <Icon name="compass" size={19} />
  </button>
  <div class="rail-sep"></div>
  <div class="rail-list">
  {#each quick as p (p.id)}
    <button
      class="rail-inst"
      class:live={store.task(p.id).state === "running"}
      class:on={at === p.id}
      title={p.name}
      aria-label={p.name}
      onclick={() => store.open(p.id)}><ProfileIcon {p} size={38} radius={11} /></button>
  {/each}
  <button class="h-ghost-icon" title={t("Nuevo perfil", "New profile")} aria-label={t("Nuevo perfil", "New profile")} onclick={() => (store.newProfileOpen = true)}>
    <Icon name="plus" size={18} />
  </button>
  </div>
  <button class="h-ghost-icon" class:active={store.view.name === "settings"} title={t("Ajustes", "Settings")} aria-label={t("Ajustes", "Settings")} onclick={() => (store.view = { name: "settings" })}>
    <Icon name="gear" size={19} />
  </button>
</nav>

<style>
  .rail {
    display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 12px 0;
    border-right: 1px solid var(--line-soft);
    background: rgba(7,10,17,.45); backdrop-filter: blur(12px);
  }
  .rail .h-ghost-icon { width: 38px; height: 38px; border-radius: 12px; }
  .rail .h-ghost-icon:disabled { opacity: .35; cursor: default; }
  .head {
    width: 38px; height: 38px; border-radius: 10px; padding: 0; position: relative; display: grid; place-items: center;
    box-shadow: 0 4px 10px rgba(0,0,0,.4);
    transition: transform var(--t-press) ease, box-shadow var(--t-press) ease;
  }
  .head:hover { transform: translateY(-1px); }
  .head.on { box-shadow: 0 0 0 2px var(--bg), 0 0 0 3.5px rgba(var(--accent-rgb), .75), 0 0 14px rgba(var(--accent-rgb), .35); }
  .head.empty { border: 1px dashed rgba(255,255,255,.22); background: rgba(255,255,255,.03); color: var(--muted); box-shadow: none; }
  .head.empty:hover { color: var(--text); border-color: rgba(255,255,255,.4); }
  .head.empty.on { border-color: rgba(var(--accent-rgb), .75); color: var(--accent-text); box-shadow: 0 0 14px rgba(var(--accent-rgb), .35); }
  .head .h-led { position: absolute; right: -3px; bottom: -3px; width: 9px; height: 9px; border: 2px solid var(--bg); }
  .rail-sep { width: 26px; height: 1px; background: var(--line); margin: 6px 0; }
  .rail-inst {
    width: 38px; height: 38px; border-radius: 11px; position: relative; padding: 0;
    display: grid; place-items: center;
    box-shadow: 0 4px 10px rgba(0,0,0,.4);
    transition: transform var(--t-press) ease, box-shadow var(--t-press) ease;
  }
  .rail-inst:hover { transform: translateY(-1px); }
  .rail-inst :global(.pico) { box-shadow: inset 0 1px 0 rgba(255,255,255,.22); }
  .rail-inst.on { box-shadow: 0 0 0 2px var(--bg), 0 0 0 3.5px rgba(var(--accent-rgb), .7); }
  .rail-inst.live::after {
    content: ""; position: absolute; right: -3px; bottom: -3px; width: 10px; height: 10px; border-radius: 50%;
    background: var(--accent); border: 2px solid var(--bg); box-shadow: 0 0 8px var(--accent);
    animation: breathe 2.4s ease-in-out infinite;
  }
  /* Respiración: el juego de ese perfil está abierto */
  @keyframes breathe {
    0%, 100% { transform: scale(1); box-shadow: 0 0 4px rgba(var(--accent-rgb), .5); filter: brightness(.85); }
    50% { transform: scale(1.18); box-shadow: 0 0 12px 2px rgba(var(--accent-rgb), .9); filter: brightness(1.15); }
  }
  @media (prefers-reduced-motion: reduce) { .rail-inst.live::after { animation: none; } }
  /* Lista desplazable sin barra visible; el padding deja lugar al anillo del elegido y al LED. */
  .rail-list {
    flex: 1; min-height: 0; width: 100%;
    display: flex; flex-direction: column; align-items: center; gap: 6px;
    overflow-y: auto; scrollbar-width: none; padding: 5px 0 8px;
    mask-image: linear-gradient(to bottom, transparent 0, #000 6px, #000 calc(100% - 14px), transparent 100%);
  }
  .rail-list::-webkit-scrollbar { display: none; }
  .rail-list > * { flex-shrink: 0; }
</style>
