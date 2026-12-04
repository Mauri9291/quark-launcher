<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { api, type Profile } from "$lib/api";
  import { store } from "$lib/store.svelte";

  // Todos los perfiles: los fijados arriba y después el resto, el último jugado primero (los nunca
  // jugados, por creación). Si no entran, la lista se desplaza; Ajustes queda fijo abajo.
  const pinned = $derived(store.profiles.filter((p) => p.pinned));
  const rest = $derived(store.profiles.filter((p) => !p.pinned));
  const at = $derived(store.view.name === "profile" ? store.view.id : null);

  // Clic derecho sobre un perfil: fijar, ajustes, borrar.
  // El perfil apuntado queda guardado aparte (no se borra al cerrar): así lo que se está
  // desarmando nunca lee un menú vacío.
  let menu = $state<{ x: number; y: number } | null>(null);
  let target = $state<Profile | null>(null);
  let confirmDel = $state(false);
  const busy = (id: string) => store.task(id).state !== "stopped";
  function openMenu(e: MouseEvent, p: Profile) {
    e.preventDefault();
    e.stopPropagation();
    // Que no se salga de la ventana (el menú mide ~200 × 150).
    target = p;
    menu = { x: Math.min(e.clientX + 6, innerWidth - 230), y: Math.min(e.clientY, innerHeight - 160) };
  }
  async function togglePin(p: Profile) {
    menu = null;
    try {
      await api.updateProfile(p.id, { pinned: !p.pinned });
      await store.refresh();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }
  function openSettings(p: Profile) {
    menu = null;
    store.open(p.id, "settings");
  }
  async function doDelete() {
    const p = target;
    if (!p) return;
    confirmDel = false;
    try {
      await api.deleteProfile(p.id, withBackups);
      if (store.view.name === "profile" && store.view.id === p.id) store.view = { name: "library" };
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
    await store.refresh();
  }

  // Copias de los mundos del perfil a borrar: la casilla sale solo si hay (destildada).
  let withBackups = $state(false);
  let delBackups = $state(0);
  $effect(() => {
    if (!confirmDel) return;
    const id = target?.id;
    withBackups = false;
    delBackups = 0;
    if (id) api.backupsList(id).then((l) => (delBackups = l.reduce((a, b) => a + b.size, 0))).catch(() => {});
  });
  const gbmb = (n: number) => (n >= 1073741824 ? `${(n / 1073741824).toFixed(1)} GB` : `${Math.max(1, Math.round(n / 1048576))} MB`);
</script>

<svelte:window
  onclick={() => (menu = null)}
  oncontextmenu={() => (menu = null)}
  onkeydown={(e) => {
    if (e.key === "Escape") { menu = null; confirmDel = false; }
  }}
  onblur={() => (menu = null)} />

{#snippet inst(p: Profile)}
  <button
    class="rail-inst"
    class:live={store.task(p.id).state === "running"}
    class:on={at === p.id}
    class:menued={!!menu && target?.id === p.id}
    title={p.name}
    aria-label={p.name}
    onclick={() => store.open(p.id)}
    oncontextmenu={(e) => openMenu(e, p)}><ProfileIcon {p} size={38} radius={11} />{#if p.pinned}<span class="pinmark"><Icon name="pin" size={9} /></span>{/if}{#if p.pack && store.task(p.id).state !== "running"}<span class="packmark" title={t("Modpack", "Modpack")} aria-hidden="true"><svg viewBox="0 0 10 10"><rect x="0" y="0" width="4" height="4" rx=".8"/><rect x="6" y="0" width="4" height="4" rx=".8"/><rect x="0" y="6" width="4" height="4" rx=".8"/><rect x="6" y="6" width="4" height="4" rx=".8"/></svg></span>{/if}</button>
{/snippet}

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
  {#each pinned as p (p.id)}{@render inst(p)}{/each}
  {#if pinned.length && rest.length}<div class="rail-sep pinsep"></div>{/if}
  {#each rest as p (p.id)}{@render inst(p)}{/each}
  <button class="h-ghost-icon" title={t("Nuevo perfil", "New profile")} aria-label={t("Nuevo perfil", "New profile")} onclick={() => (store.newProfileOpen = true)}>
    <Icon name="plus" size={18} />
  </button>
  </div>
  <button class="h-ghost-icon" class:active={store.view.name === "settings"} title={t("Ajustes", "Settings")} aria-label={t("Ajustes", "Settings")} onclick={() => (store.view = { name: "settings" })}>
    <Icon name="gear" size={19} />
  </button>
</nav>

{#if menu && target}
  {@const p = target}
  <div class="h-menu ctx" role="menu" style="left:{menu.x}px;top:{menu.y}px" onclick={(e) => e.stopPropagation()} onkeydown={() => {}} tabindex="-1">
    <span class="h-menu-sep head-sep">{p.name}</span>
    <button class="h-menu-item" role="menuitem" onclick={() => togglePin(p)}><Icon name="pin" size={15} />{p.pinned ? t("Desfijar", "Unpin") : t("Fijar arriba", "Pin to top")}</button>
    <button class="h-menu-item" role="menuitem" onclick={() => openSettings(p)}><Icon name="gear" size={15} />{t("Ajustes del perfil", "Profile settings")}</button>
    <button class="h-menu-item del" role="menuitem" disabled={busy(p.id)} title={busy(p.id) ? t("Está en uso: cerrá el juego o esperá que termine", "It’s in use: close the game or wait for it to finish") : ""}
      onclick={() => { menu = null; confirmDel = true; }}><Icon name="trash" size={15} />{t("Borrar perfil", "Delete profile")}</button>
  </div>
{/if}

{#if confirmDel && target}
  {@const p = target}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmDel = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="rdel">
      <span class="h-tag">{t("CONFIRMAR", "CONFIRM")}</span>
      <h2 id="rdel">{t(`¿Borrar «${p.name}»?`, `Delete “${p.name}”?`)}</h2>
      <p class="sub">{t("Se borra la carpeta del perfil con todos sus mundos. No se puede deshacer.", "The profile folder is deleted with all its worlds. This can't be undone.")}</p>
      {#if delBackups > 0}
        <div class="bk-opt"><button class="h-toggle" role="switch" aria-checked={withBackups} aria-labelledby="bkopt" onclick={() => (withBackups = !withBackups)}></button><span id="bkopt">{t(`Borrar también las copias de sus mundos (${gbmb(delBackups)})`, `Also delete its world backups (${gbmb(delBackups)})`)}</span></div>
      {/if}
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus onclick={() => (confirmDel = false)}>{t("Cancelar", "Cancel")}</button>
        <button class="btn-txt danger-fill" onclick={doDelete}>{t("Borrar perfil", "Delete profile")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .ctx { position: fixed; z-index: 60; min-width: 200px; }
  .ctx .h-menu-item { width: 100%; }
  .ctx .head-sep { margin: 0 4px 2px; padding: 2px 0 6px; border-top: 0; border-bottom: 1px solid var(--line); text-transform: none; letter-spacing: 0; font-size: 11.5px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 200px; }
  .ctx .del { color: var(--signal-danger-text); }
  .ctx .del :global(svg) { color: var(--signal-danger-text); }
  .rail-inst.menued { box-shadow: 0 0 0 2px var(--bg), 0 0 0 3.5px rgba(255,255,255,.35); }
  .pinsep { margin: 2px 0; }
  /* Sello de modpack: abajo a la derecha (el LED de "en curso" lo reemplaza mientras juega). */
  .packmark {
    position: absolute; right: -3px; bottom: -3px; width: 15px; height: 15px; border-radius: 5px;
    display: grid; place-items: center; background: var(--bg); box-shadow: 0 0 0 1px rgba(var(--accent-rgb), .35);
  }
  .packmark svg { width: 9px; height: 9px; fill: var(--accent-text); }
  .pinmark {
    position: absolute; left: -3px; top: -3px; width: 15px; height: 15px; border-radius: 50%;
    display: grid; place-items: center; background: var(--bg); color: var(--accent-text);
    border: 1px solid rgba(var(--accent-rgb), .55);
  }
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
  .bk-opt { display: flex; align-items: center; gap: 10px; font-size: 12.5px; margin: 4px 0 2px; }
</style>
