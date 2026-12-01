<script lang="ts">
  import Face from "./Face.svelte";
  import Icon from "./Icon.svelte";
  import { store } from "$lib/store.svelte";

  const acc = $derived(store.account);
  let checking = $state(false);
  let confirmOut = $state(false);

  const statusText = $derived(
    !acc
      ? ""
      : acc.status === "ready"
        ? "Minecraft: Java Edition · lista para jugar"
        : acc.status === "pending_mojang"
          ? "Microsoft y Xbox conectados · esperando la aprobación de Mojang"
          : "Esta cuenta no tiene Minecraft: Java Edition",
  );

  async function recheck() {
    checking = true;
    await store.refreshAccount();
    checking = false;
  }

  // Nodos del recorrido: se encienden hasta donde llegó la cuenta.
  const reached = $derived(!acc ? 0 : acc.status === "pending_mojang" ? 3 : 5);
  const NODES = ["Microsoft (navegador)", "Xbox Live", "XSTS", "Minecraft Services", "Licencia"];
</script>

<section class="view">
  <div class="acc-grid">
    <aside class="h-settings-nav">
      <div><span class="h-tag">AJUSTES</span><h2>Quark</h2></div>
      <div class="nav">
        <button class="facet on">Cuentas y seguridad</button>
      </div>
      <div class="spacer"></div>
      <span class="h-readout dim">QUARK {store.info?.version ?? ""}</span>
    </aside>

    <div class="acc-main h-settings-grid">
      <div class="h-settings-section">
        <div class="h-settings-head">
          <h3>Cuenta de Microsoft</h3>
        </div>
        {#if acc}
          <div class="h-settings-row">
            <div class="acc-row">
              <Face url={acc.skinUrl} name={acc.mcName ?? acc.gamertag} size={36} />
              <div>
                <div class="name">
                  {acc.mcName ?? acc.gamertag}
                  {#if acc.status === "ready"}<span class="h-chip">Activa</span>
                  {:else if acc.status === "pending_mojang"}<span class="h-chip pending">Esperando a Mojang</span>
                  {:else}<span class="h-chip bad">Sin Minecraft</span>{/if}
                </div>
                <div class="sub">{statusText}{acc.mcName && acc.mcName !== acc.gamertag ? ` · Xbox: ${acc.gamertag}` : ""}</div>
              </div>
            </div>
            <div class="btns">
              {#if acc.status !== "ready"}
                <button class="btn-txt" disabled={checking} onclick={recheck}>{checking ? "Consultando…" : "Volver a consultar"}</button>
              {/if}
              <button class="btn-txt danger" onclick={() => (confirmOut = true)}>Cerrar sesión</button>
            </div>
          </div>
        {:else}
          <div class="h-settings-row">
            <div><div class="rt">Sin cuenta</div><div class="sub">Para jugar hace falta una cuenta de Microsoft con Minecraft: Java Edition.</div></div>
            <button class="h-primary wide" onclick={() => store.startLogin()}>Iniciar sesión</button>
          </div>
        {/if}
      </div>

      <div class="h-settings-section">
        <h3>Cómo se protege tu cuenta</h3>
        <div class="flow">
          {#each NODES as n, i (n)}
            {#if i > 0}<span class="arr" class:hot={i < reached}></span>{/if}
            <span class="node" class:hot={i < reached}>{n}</span>
          {/each}
        </div>
        <div class="sec-list">
          <div class="sec"><Icon name="shield" size={18} /><div><b>Tu contraseña nunca pasa por Quark</b><span>El inicio de sesión se hace en la página oficial de Microsoft, en tu navegador (OAuth con PKCE). La app solo recibe un permiso, no tu clave.</span></div></div>
          <div class="sec"><Icon name="shield" size={18} /><div><b>Sesión guardada en el Administrador de credenciales de Windows</b><span>Protegida con tu usuario de Windows. En la carpeta de Quark solo queda el nombre de la cuenta, sin tokens.</span></div></div>
          <div class="sec"><Icon name="shield" size={18} /><div><b>Sesión que se renueva sola</b><span>El permiso para jugar dura 24 horas y se pide uno nuevo al lanzar. Si Microsoft lo revoca, te lo avisamos.</span></div></div>
          <div class="sec"><Icon name="check" size={18} /><div><b>Descargas verificadas</b><span>Cada archivo del juego se compara con su hash SHA-1 antes de usarse.</span></div></div>
        </div>
      </div>
    </div>
  </div>
</section>

{#if confirmOut && acc}
  <div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (confirmOut = false)}>
    <div class="h-modal confirm" role="dialog" aria-modal="true" aria-labelledby="cout">
      <span class="h-tag">CONFIRMAR</span>
      <h2 id="cout">¿Cerrar la sesión de {acc.mcName ?? acc.gamertag}?</h2>
      <p class="sub">Se borra la sesión guardada en Windows. Para volver a jugar vas a tener que iniciar sesión de nuevo.</p>
      <div class="m-actions">
        <!-- svelte-ignore a11y_autofocus -->
        <button class="btn-txt" autofocus onclick={() => (confirmOut = false)}>Cancelar</button>
        <button class="btn-txt danger-fill" onclick={async () => { await store.logout(); confirmOut = false; }}>Cerrar sesión</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .acc-grid { display: grid; grid-template-columns: 190px 1fr; height: 100%; min-height: 0; }
  .h-settings-nav { display: flex; flex-direction: column; gap: 16px; }
  .nav { display: flex; flex-direction: column; gap: 2px; }
  .facet { display: flex; align-items: center; padding: 6px 8px; border-radius: 8px; font-size: 12px; color: var(--muted); text-align: left; }
  .facet.on { color: var(--accent-text); background: rgba(var(--accent-rgb), .14); }
  .acc-main { overflow-y: auto; padding: 22px 30px 30px; }
  .acc-main .h-settings-section { margin-bottom: 18px; max-width: 760px; }
  .acc-main :global(.h-settings-row) { flex-wrap: wrap; gap: 12px; }
  .acc-row { display: flex; align-items: center; gap: 12px; flex: 1 1 280px; min-width: 0; }
  .name { font-size: 13px; font-weight: 700; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .h-chip { white-space: nowrap; }
  .h-chip.pending { color: #fde68a; border-color: rgba(245,184,75,.35); background: rgba(245,184,75,.1); }
  .h-chip.bad { color: var(--signal-danger-text); border-color: rgba(239,68,68,.35); background: rgba(239,68,68,.1); }
  .btns { display: flex; gap: 6px; }
  .rt { font-size: 13px; font-weight: 600; }

  .flow { display: flex; align-items: center; flex-wrap: wrap; row-gap: 8px; margin: 12px 0 4px; }
  .flow .node { padding: 6px 10px; border-radius: 8px; font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); border: 1px solid var(--line); background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .flow .node.hot { color: var(--accent-text); border-color: rgba(var(--accent-rgb), .4); }
  .flow .arr { width: 22px; height: 1px; background: var(--line); }
  .flow .arr.hot { background: linear-gradient(90deg, rgba(var(--accent-rgb), .1), rgba(var(--accent-rgb), .7)); }

  .sec-list { display: flex; flex-direction: column; }
  .sec { display: grid; grid-template-columns: 22px 1fr; gap: 12px; padding: 11px 2px; border-bottom: 1px solid rgba(255,255,255,.05); font-size: 12.5px; }
  .sec:last-child { border-bottom: none; }
  .sec :global(svg) { color: var(--accent); filter: drop-shadow(0 0 5px rgba(var(--accent-rgb), .6)); margin-top: 1px; }
  .sec b { font-weight: 600; }
  .sec span { display: block; font-size: 11.5px; color: var(--muted); margin-top: 2px; line-height: 1.45; }
  .confirm { width: 420px; padding: 22px; display: flex; flex-direction: column; gap: 12px; }
</style>
