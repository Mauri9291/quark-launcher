<script lang="ts">
  // Tu personaje: se abre con la cabeza del riel. Sin cuenta, es el lugar para iniciar sesión.
  // (La preview 3D y los aspectos llegan en la etapa de aspectos.)
  import Face from "./Face.svelte";
  import { store } from "$lib/store.svelte";

  const acc = $derived(store.account);
  let checking = $state(false);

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
</script>

<section class="view">
  {#if !acc}
    <div class="login">
      <span class="h-tag">TU CUENTA</span>
      <h1>Iniciá sesión para jugar</h1>
      <p class="sub">Con tu cuenta de Microsoft que tenga Minecraft: Java Edition. Se abre la página oficial de Microsoft en el navegador: tu contraseña nunca pasa por Quark.</p>
      <button class="h-primary wide" onclick={() => store.startLogin()}>Iniciar sesión</button>
    </div>
  {:else}
    <header class="head">
      <Face url={acc.skinUrl} name={acc.mcName ?? acc.gamertag} size={52} />
      <div>
        <span class="h-tag">TU PERSONAJE</span>
        <h1>{acc.mcName ?? acc.gamertag}</h1>
        <div class="sub">{statusText}{acc.mcName && acc.mcName !== acc.gamertag ? ` · Xbox: ${acc.gamertag}` : ""}</div>
      </div>
      <div class="spacer"></div>
      {#if acc.status !== "ready"}
        <button class="btn-txt" disabled={checking} onclick={recheck}>{checking ? "Consultando…" : "Volver a consultar"}</button>
      {/if}
    </header>
  {/if}
</section>

<style>
  .view { display: flex; flex-direction: column; min-height: 0; overflow-y: auto; padding: 28px 34px; }
  .login { max-width: 460px; margin: 8vh 0 0 4vw; display: flex; flex-direction: column; align-items: flex-start; gap: 12px; }
  .login h1, .head h1 { font-size: 24px; font-weight: 700; margin: 2px 0 0; letter-spacing: -.01em; }
  .login .sub { font-size: 13px; line-height: 1.55; margin-bottom: 8px; }
  .head { display: flex; align-items: center; gap: 16px; }
  .head .sub { font-size: 12px; margin-top: 3px; }
  .spacer { flex: 1; }
</style>
