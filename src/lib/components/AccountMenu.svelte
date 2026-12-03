<script lang="ts">
  // Nombre de la cuenta activa en la barra de título; despliega el menú de cuentas (§12).
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import { store } from "$lib/store.svelte";

  let open = $state(false);
  let confirmOut = $state(false);
  let root = $state<HTMLElement>();

  const a = $derived(store.account);
  const name = (x: { mcName: string | null; gamertag: string }) => x.mcName ?? x.gamertag;

  function onDoc(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (confirmOut) confirmOut = false;
      else open = false;
    }
  }
  async function pick(id: string) {
    open = false;
    if (id !== store.accounts.active) await store.switchAccount(id);
  }
  function add() {
    open = false;
    store.startLogin();
  }
</script>

<svelte:window onmousedown={onDoc} onkeydown={onKey} />

{#if a}
  <div class="am" bind:this={root}>
    <button class="acct" class:open title="Cuentas" aria-haspopup="menu" aria-expanded={open} onclick={() => (open = !open)}>
      <Face url={a.skinUrl} name={name(a)} />
      {name(a)}
      {#if a.status !== "ready"}<span class="h-led {a.status === 'pending_mojang' ? 'warn' : 'danger'}" title={a.status === "pending_mojang" ? "Esperando la aprobación de Mojang" : "Sin Minecraft"}></span>{/if}
      <span class="chev"><Icon name="chev" size={12} /></span>
    </button>
    {#if open}
      <div class="h-menu menu" role="menu">
        <span class="h-menu-sep">CUENTAS</span>
        {#each store.accounts.accounts as x (x.id)}
          <button class="h-menu-item" class:active={x.id === store.accounts.active} role="menuitem" onclick={() => pick(x.id)}>
            <Face url={x.skinUrl} name={name(x)} size={18} />
            <span class="nm">{name(x)}</span>
            {#if x.status !== "ready"}<span class="h-led {x.status === 'pending_mojang' ? 'warn' : 'danger'}"></span>{/if}
            {#if x.id === store.accounts.active}<Icon name="check" size={14} />{/if}
          </button>
        {/each}
        <div class="line"></div>
        <button class="h-menu-item" role="menuitem" onclick={add}><Icon name="userPlus" size={15} />Agregar otra cuenta</button>
        <button class="h-menu-item out" role="menuitem" onclick={() => { open = false; confirmOut = true; }}><Icon name="logout" size={15} />Cerrar sesión</button>
      </div>
    {/if}
  </div>

  {#if confirmOut}
    <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmOut = false)}>
      <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cout">
        <span class="h-tag">CONFIRMAR</span>
        <h2 id="cout">¿Cerrar la sesión de {name(a)}?</h2>
        <p class="sub">Se borra la sesión guardada en Windows y los aspectos que guardaste para esta cuenta. Para volver a jugar con ella vas a tener que iniciar sesión de nuevo.</p>
        <div class="m-actions">
          <!-- svelte-ignore a11y_autofocus -->
          <button class="btn-txt" autofocus onclick={() => (confirmOut = false)}>Cancelar</button>
          <button class="btn-txt danger-fill" onclick={async () => { await store.logout(); confirmOut = false; }}>Cerrar sesión</button>
        </div>
      </div>
    </div>
  {/if}
{/if}

<style>
  .am { position: relative; -webkit-app-region: no-drag; }
  .acct { display: flex; align-items: center; gap: 7px; padding: 3px 7px 3px 3px; border-radius: var(--r-pill); font-size: 11.5px; font-weight: 600; }
  .acct:hover, .acct.open { background: rgba(255,255,255,.06); }
  .acct .h-led { width: 6px; height: 6px; }
  .chev { color: var(--muted); display: grid; transition: transform var(--t-press) ease; }
  .acct.open .chev { transform: rotate(180deg); }
  .menu { position: absolute; top: calc(100% + 6px); right: 0; min-width: 220px; z-index: 60; }
  .menu .h-menu-item { width: 100%; }
  .menu .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: left; }
  .menu .h-led { width: 6px; height: 6px; }
  .line { height: 1px; background: var(--line); margin: 5px 2px; }
  .out { color: var(--signal-danger-text); }
  .out :global(svg) { color: var(--signal-danger-text); }
  .confirm { width: 420px; padding: 22px; display: flex; flex-direction: column; gap: 12px; }
  .m-actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
