<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Tu personaje: se abre con la cabeza del riel. Sin cuenta, es el lugar para iniciar sesión.
  // Con cuenta: preview 3D animada, aspectos guardados (skin + capa) y "Usar" para ponerlos en Minecraft.
  import AspectEditor from "./AspectEditor.svelte";
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import SkinFront from "./SkinFront.svelte";
  import SkinPreview, { type Anim } from "./SkinPreview.svelte";
  import { api, capeUrl, skinUrl, type Aspect, type AspectsView } from "$lib/api";
  import { store } from "$lib/store.svelte";

  const acc = $derived(store.account);
  let checking = $state(false);
  let view = $state<AspectsView | null>(null);
  let loadError = $state<string | null>(null);
  let selected = $state<string | null>(null);
  let anim = $state<Anim>("walk");
  let applying = $state(false);
  let editor = $state<{ aspect: Aspect | null } | null>(null);
  let menuFor = $state<string | null>(null);
  let confirmDel = $state<Aspect | null>(null);

  const statusText = $derived(
    !acc
      ? ""
      : acc.status === "ready"
        ? t("Minecraft: Java Edition · lista para jugar", "Minecraft: Java Edition · ready to play")
        : acc.status === "pending_mojang"
          ? t("Microsoft y Xbox conectados · esperando la aprobación de Mojang", "Microsoft and Xbox connected · waiting for Mojang’s approval")
          : t("Esta cuenta no tiene Minecraft: Java Edition", "This account doesn’t own Minecraft: Java Edition"),
  );

  // Al cambiar de cuenta, traer sus aspectos (y lo que tiene puesto).
  const accId = $derived(acc?.id ?? null);
  $effect(() => {
    const id = accId;
    view = null;
    selected = null;
    loadError = null;
    if (id) load(id);
  });

  async function load(id: string) {
    try {
      const v = await api.aspectsGet(id);
      if (id !== accId) return;
      view = v;
      if (!selected || !v.aspects.some((a) => a.id === selected)) selected = v.inUse ?? v.aspects[0]?.id ?? null;
      // La cara del riel puede haber cambiado (skin puesta desde otro lado).
      store.accounts = await api.accountsGet();
    } catch (e) {
      loadError = String(e);
    }
  }

  const sel = $derived(view?.aspects.find((a) => a.id === selected) ?? null);
  const ANIMS: [Anim, string][] = $derived([["idle", t("Quieto", "Idle")], ["walk", t("Caminar", "Walk")], ["run", t("Correr", "Run")], ["spin", t("Girar", "Spin")]]);
  const useBlocked = $derived(
    !acc || !view || !sel
      ? t("Elegí un aspecto.", "Pick an aspect.")
      : acc.status !== "ready"
        ? t("La cuenta todavía no puede jugar.", "The account can’t play yet.")
        : !view.online
          ? t("Sin conexión con Minecraft: los aspectos se pueden ver y editar, pero no usar.", "No connection to Minecraft: aspects can be viewed and edited, but not used.")
          : sel.id === view.inUse
            ? null
            : null,
  );
  const inUse = $derived(!!sel && sel.id === view?.inUse);

  async function recheck() {
    checking = true;
    await store.refreshAccount();
    checking = false;
    if (accId) load(accId);
  }

  async function apply() {
    if (!acc || !sel || applying) return;
    applying = true;
    try {
      view = await api.aspectApply(acc.id, sel.id);
      store.accounts = await api.accountsGet();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
      if (accId) load(accId);
    } finally {
      applying = false;
    }
  }

  // Capas: el clic cambia la capa del aspecto elegido (un aspecto es skin + capa). Si ese
  // aspecto es el puesto en Minecraft, se aplica en el momento; si no, queda para "Usar".
  let capeBusy = $state(false);
  async function setCape(capeId: string | null) {
    if (!acc || !sel || !view || capeBusy || (sel.capeId ?? null) === capeId) return;
    const [accountId, aspectId, wasInUse] = [acc.id, sel.id, inUse];
    capeBusy = true;
    try {
      await api.aspectUpdate(accountId, aspectId, capeId ? { capeId } : { clearCape: true });
      if (view) view.aspects = view.aspects.map((a) => (a.id === aspectId ? { ...a, capeId } : a));
      if (wasInUse && !useBlocked) {
        view = await api.aspectApply(accountId, aspectId);
        store.accounts = await api.accountsGet();
      }
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
      load(accountId);
    } finally {
      capeBusy = false;
    }
  }

  async function duplicate(a: Aspect) {
    menuFor = null;
    if (!acc) return;
    try {
      const d = await api.aspectDuplicate(acc.id, a.id);
      await load(acc.id);
      selected = d.id;
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
  }

  async function remove(a: Aspect) {
    if (!acc) return;
    try {
      await api.aspectDelete(acc.id, a.id);
      confirmDel = null;
      if (selected === a.id) selected = null;
      await load(acc.id);
    } catch (e) {
      confirmDel = null;
      store.banner = { kind: "warn", text: String(e) };
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (menuFor && !(e.target as Element).closest(".amenu, .more")) menuFor = null;
  }
</script>

<svelte:window onclick={onWindowClick} />

<section class="view">
  {#if !acc}
    <div class="login">
      <span class="h-tag">{t("TU CUENTA", "YOUR ACCOUNT")}</span>
      <h1>{t("Iniciá sesión para jugar", "Sign in to play")}</h1>
      <p class="sub">{t("Con tu cuenta de Microsoft que tenga Minecraft: Java Edition. Se abre la página oficial de Microsoft en el navegador: tu contraseña nunca pasa por Quark.", "With your Microsoft account that owns Minecraft: Java Edition. Microsoft’s official page opens in the browser: your password never goes through Quark.")}</p>
      <button class="h-primary wide" onclick={() => store.startLogin()}>{t("Iniciar sesión", "Sign in")}</button>
    </div>
  {:else}
    <header class="head">
      <Face url={acc.skinUrl} name={acc.mcName ?? acc.gamertag} size={44} />
      <div>
        <span class="h-tag">{t("TU PERSONAJE", "YOUR CHARACTER")}</span>
        <h1>{acc.mcName ?? acc.gamertag}</h1>
        <div class="sub">{statusText}{acc.mcName && acc.mcName !== acc.gamertag ? ` · Xbox: ${acc.gamertag}` : ""}</div>
      </div>
      <div class="spacer"></div>
      {#if acc.status !== "ready"}
        <button class="btn-txt" disabled={checking} onclick={recheck}>{checking ? t("Consultando…", "Checking…") : t("Volver a consultar", "Check again")}</button>
      {/if}
    </header>

    {#if loadError}
      <p class="sub err">{loadError}</p>
    {:else if !view}
      <p class="sub">{t("Consultando tu skin…", "Checking your skin…")}</p>
    {:else}
      <div class="body">
        <div class="stage-col">
          <div class="stage">
            {#if sel}
              <SkinPreview skin={skinUrl(acc.id, sel.skin)} cape={sel.capeId ? capeUrl(acc.id, sel.capeId) : null} variant={sel.variant} animation={anim} width={280} height={390} />
            {:else}
              <p class="sub">{t("Todavía no hay aspectos.", "No aspects yet.")}</p>
            {/if}
            {#if inUse}<span class="h-chip use">{t("En uso", "In use")}</span>{/if}
          </div>
          <div class="h-segment anims">
            {#each ANIMS as [k, label] (k)}
              <button class="h-segment-btn" class:active={anim === k} onclick={() => (anim = k)}>{label}</button>
            {/each}
          </div>
          <div class="apply">
            <button class="h-primary wide" disabled={!!useBlocked || inUse || applying} onclick={apply}>
              {applying ? t("Poniéndolo…", "Applying…") : inUse ? t("Puesto en Minecraft", "Worn in Minecraft") : t("Usar este aspecto", "Use this aspect")}
            </button>
            {#if useBlocked}<p class="sub small">{useBlocked}</p>{:else if !inUse}<p class="sub small">{t("Se cambia en Minecraft: lo vas a ver en el juego y en cualquier server.", "It changes in Minecraft: you’ll see it in game and on any server.")}</p>{/if}
          </div>
        </div>

        <div class="list-col">
          <div class="lhead">
            <span class="h-tag">{t("ASPECTOS", "ASPECTS")}</span>
            <span class="h-readout dim">{view.aspects.length}</span>
            {#if !view.online}<span class="h-chip pending" title={view.error ?? ""}>{t("Sin conexión", "Offline")}</span>{/if}
          </div>
          <div class="grid">
            {#each view.aspects as a (a.id)}
              <div class="card" class:on={selected === a.id}>
                <button class="pick" onclick={() => (selected = a.id)} aria-label={t(`Ver ${a.name}`, `View ${a.name}`)}>
                  <span class="fig"><SkinFront skin={skinUrl(acc.id, a.skin)} variant={a.variant} scale={3} /></span>
                  <span class="nm">{a.name}</span>
                  <span class="meta">
                    {#if a.id === view.inUse}<span class="dot"></span>{t("En uso", "In use")}{:else}{a.variant === "slim" ? t("Finitos", "Slim") : t("Clásicos", "Classic")}{/if}
                    {#if a.capeId}· {view.capes.find((c) => c.id === a.capeId)?.alias ?? t("Capa", "Cape")}{/if}
                  </span>
                </button>
                <button class="more" aria-label={t(`Más opciones de ${a.name}`, `More options for ${a.name}`)} onclick={() => (menuFor = menuFor === a.id ? null : a.id)}><Icon name="sliders" size={13} /></button>
                {#if menuFor === a.id}
                  <div class="h-menu amenu" role="menu">
                    <button class="h-menu-item" role="menuitem" onclick={() => { menuFor = null; editor = { aspect: a }; }}><Icon name="image" size={14} />{t("Editar", "Edit")}</button>
                    <button class="h-menu-item" role="menuitem" onclick={() => duplicate(a)}><Icon name="plus" size={14} />{t("Duplicar", "Duplicate")}</button>
                    <button class="h-menu-item del" role="menuitem" disabled={a.id === view.inUse} title={a.id === view.inUse ? t("Está puesto en Minecraft", "It’s worn in Minecraft") : ""} onclick={() => { menuFor = null; confirmDel = a; }}><Icon name="trash" size={14} />{t("Borrar", "Delete")}</button>
                  </div>
                {/if}
              </div>
            {/each}
            <button class="card new" onclick={() => (editor = { aspect: null })}>
              <span class="plus"><Icon name="plus" size={20} /></span>
              <span class="nm">{t("Nuevo aspecto", "New aspect")}</span>
              <span class="meta">{t("Desde un PNG", "From a PNG")}</span>
            </button>
          </div>

          <div class="lhead capes-head">
            <span class="h-tag">{t("CAPAS", "CAPES")}</span>
            <span class="h-readout dim">{view.capes.length}</span>
            {#if sel}
              <span class="sub small hint">
                {capeBusy
                  ? t("Cambiando la capa…", "Changing the cape…")
                  : inUse && !useBlocked
                    ? t("Se cambia en Minecraft al instante.", "It changes in Minecraft right away.")
                    : t(`Se guarda en «${sel.name}»; para ponerla en Minecraft, tocá Usar.`, `It’s saved in “${sel.name}”; to wear it in Minecraft, press Use.`)}
              </span>
            {/if}
          </div>
          {#if view.capes.length}
            <div class="capes">
              <button class="ctile" class:on={!!sel && !sel.capeId} disabled={!sel || capeBusy} onclick={() => setCape(null)}>
                <span class="cfront none"><Icon name="close" size={16} /></span>
                <span class="nm">{t("Sin capa", "No cape")}</span>
              </button>
              {#each view.capes as c (c.id)}
                <button class="ctile" class:on={sel?.capeId === c.id} disabled={!sel || capeBusy} title={c.alias} onclick={() => setCape(c.id)}>
                  <span class="cfront" style="background-image:url('{capeUrl(acc.id, c.id)}')"></span>
                  <span class="nm">{c.alias}</span>
                </button>
              {/each}
            </div>
          {:else}
            <p class="sub small left">{t("Esta cuenta no tiene capas (o no se pudieron consultar).", "This account has no capes (or they couldn’t be checked).")}</p>
          {/if}
        </div>
      </div>
    {/if}
  {/if}
</section>

{#if editor && acc && view}
  <AspectEditor
    accountId={acc.id}
    capes={view.capes}
    aspect={editor.aspect}
    onclose={() => (editor = null)}
    onsaved={() => { editor = null; load(acc.id); }} />
{/if}

{#if confirmDel}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmDel = null)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cdasp">
      <span class="h-tag">{t("CONFIRMAR", "CONFIRM")}</span>
      <h2 id="cdasp">{t(`¿Borrar «${confirmDel.name}»?`, `Delete “${confirmDel.name}”?`)}</h2>
      <p class="sub">{t("Se borra de Quark. Si lo tenías puesto en Minecraft antes, eso no cambia.", "It’s deleted from Quark. If you wore it in Minecraft before, that doesn’t change.")}</p>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus onclick={() => (confirmDel = null)}>{t("Cancelar", "Cancel")}</button>
        <button class="btn-txt danger-fill" onclick={() => confirmDel && remove(confirmDel)}>{t("Borrar", "Delete")}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow-y: auto; padding: 24px 30px 30px; gap: 18px; }
  .login { max-width: 460px; margin: 8vh 0 0 4vw; display: flex; flex-direction: column; align-items: flex-start; gap: 12px; }
  .login h1, .head h1 { font-size: 24px; font-weight: 700; margin: 2px 0 0; letter-spacing: -.01em; }
  .login .sub { font-size: 13px; line-height: 1.55; margin-bottom: 8px; }
  .head { display: flex; align-items: center; gap: 16px; }
  .head .sub { font-size: 12px; margin-top: 3px; }
  .spacer { flex: 1; }
  .err { color: var(--signal-danger-text); }
  .small { font-size: 11.5px; margin: 0; text-align: center; }

  .body { display: grid; grid-template-columns: 300px 1fr; gap: 26px; align-items: start; }
  .stage-col { display: flex; flex-direction: column; gap: 10px; }
  .stage {
    position: relative; height: 400px; border-radius: 16px; display: grid; place-items: center; overflow: hidden;
    background: radial-gradient(circle at 50% 30%, rgba(var(--accent-rgb), .18), var(--bg-deep) 68%); box-shadow: var(--shadow-sunken);
  }
  .stage .use { position: absolute; top: 12px; left: 12px; }
  .anims { width: 100%; }
  .anims .h-segment-btn { padding: 6px 4px; font-size: 11.5px; }
  .apply { display: flex; flex-direction: column; gap: 6px; }
  .apply .h-primary { width: 100%; }
  .apply .h-primary:disabled { opacity: .55; cursor: default; }

  .list-col { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .lhead { display: flex; align-items: center; gap: 10px; }
  .h-chip.pending { color: #fde68a; border-color: rgba(245,184,75,.35); background: rgba(245,184,75,.1); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); gap: 10px; }
  .card { position: relative; border-radius: 14px; background: rgba(255,255,255,.025); border: 1px solid var(--line-soft); transition: background 140ms ease, border-color 140ms ease, transform var(--t-press) ease; }
  .card:hover { background: rgba(255,255,255,.05); transform: translateY(-1px); }
  .card.on { border-color: rgba(var(--accent-rgb), .6); background: rgba(var(--accent-rgb), .08); box-shadow: 0 0 16px rgba(var(--accent-rgb), .15); }
  .pick, .card.new { width: 100%; display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 14px 8px 12px; }
  .fig { height: 104px; display: grid; place-items: center; }
  .nm { font-size: 12.5px; font-weight: 600; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .05em; color: var(--muted); text-transform: uppercase; display: flex; align-items: center; gap: 5px; text-align: center; }
  .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--accent); box-shadow: 0 0 6px var(--accent); }
  .more { position: absolute; top: 6px; right: 6px; width: 24px; height: 24px; border-radius: 8px; display: grid; place-items: center; color: var(--muted); opacity: 0; transition: opacity 120ms ease; }
  .card:hover .more, .more:focus-visible { opacity: 1; }
  .more:hover { color: var(--text); background: rgba(255,255,255,.08); }
  .amenu { position: absolute; top: 32px; right: 6px; z-index: 20; min-width: 150px; }
  .amenu .h-menu-item { width: 100%; }
  .del { color: var(--signal-danger-text); }
  .del :global(svg) { color: var(--signal-danger-text); }
  .card.new { border-style: dashed; border-color: rgba(255,255,255,.14); color: var(--muted); }
  .card.new:hover { color: var(--text); border-color: rgba(var(--accent-rgb), .5); }
  .plus { height: 104px; display: grid; place-items: center; }
  /* Capas: frente de la capa = 10×16 px de la textura de 64×32 (x 1, y 1), ×4 y pixelado */
  .capes-head { margin-top: 10px; }
  .hint { text-align: left; }
  .left { text-align: left; }
  .capes { display: grid; grid-template-columns: repeat(auto-fill, minmax(88px, 1fr)); gap: 8px; }
  .ctile {
    display: flex; flex-direction: column; align-items: center; gap: 7px; padding: 12px 6px 10px; border-radius: 12px;
    background: rgba(255,255,255,.025); border: 1px solid var(--line-soft); transition: background 140ms ease, border-color 140ms ease, transform var(--t-press) ease;
  }
  .ctile:hover:not(:disabled) { background: rgba(255,255,255,.05); transform: translateY(-1px); }
  .ctile.on { border-color: rgba(var(--accent-rgb), .6); background: rgba(var(--accent-rgb), .08); box-shadow: 0 0 16px rgba(var(--accent-rgb), .15); }
  .ctile:disabled { cursor: default; opacity: .6; }
  .ctile.on:disabled { opacity: 1; }
  .ctile .nm { font-size: 11.5px; }
  .cfront { width: 40px; height: 64px; border-radius: 4px; background-size: 256px 128px; background-position: -4px -4px; image-rendering: pixelated; box-shadow: 0 4px 10px rgba(0,0,0,.4), 0 0 0 1px rgba(255,255,255,.08); }
  .cfront.none { display: grid; place-items: center; background: rgba(255,255,255,.04); color: var(--muted); box-shadow: inset 0 0 0 1px rgba(255,255,255,.08); }
  .confirm { width: 420px; padding: 22px; display: flex; flex-direction: column; gap: 12px; }
  .m-actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
