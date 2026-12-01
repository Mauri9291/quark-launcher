<script lang="ts">
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { store } from "$lib/store.svelte";

  // Accesos rápidos: los 5 perfiles jugados más recientemente (regla 14).
  const quick = $derived(store.profiles.slice(0, 5));
  const at = $derived(store.view.name === "profile" ? store.view.id : null);
</script>

<nav class="rail">
  <button class="h-ghost-icon" class:active={store.view.name === "library"} title="Biblioteca" aria-label="Biblioteca" onclick={() => (store.view = { name: "library" })}>
    <Icon name="grid" size={19} />
  </button>
  <button class="h-ghost-icon" class:active={store.view.name === "explore"} title="Explorar mods y packs" aria-label="Explorar" onclick={() => (store.view = { name: "explore" })}>
    <Icon name="compass" size={19} />
  </button>
  <div class="rail-sep"></div>
  {#each quick as p (p.id)}
    <button
      class="rail-inst"
      class:live={store.task(p.id).state === "running"}
      class:on={at === p.id}
      title={p.name}
      aria-label={p.name}
      onclick={() => store.open(p.id)}><ProfileIcon {p} size={38} radius={11} /></button>
  {/each}
  <button class="h-ghost-icon" title="Nuevo perfil" aria-label="Nuevo perfil" onclick={() => (store.newProfileOpen = true)}>
    <Icon name="plus" size={18} />
  </button>
  <div class="grow"></div>
  <button class="h-ghost-icon" class:active={store.view.name === "account"} title="Cuentas y seguridad" aria-label="Cuentas y seguridad" onclick={() => (store.view = { name: "account" })}>
    <Icon name="shield" size={19} />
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
  .grow { flex: 1; }
</style>
