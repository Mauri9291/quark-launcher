<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  import Icon from "./Icon.svelte";
  import type { AuthStepName } from "$lib/api";
  import { store } from "$lib/store.svelte";

  const STEPS: { key: AuthStepName; label: string }[] = $derived([
    { key: "browser", label: t("Iniciar sesión en la página de Microsoft", "Sign in on Microsoft's page") },
    { key: "microsoft", label: t("Permiso de Microsoft", "Microsoft permission") },
    { key: "xbox", label: "Xbox Live" },
    { key: "minecraft", label: "Minecraft Services" },
    { key: "profile", label: t("Licencia y perfil", "License and profile") },
  ]);

  const login = $derived(store.login!);
  const done = $derived(!login.busy && !login.error);
  const acc = $derived(store.account);

  function led(state: string | undefined) {
    if (state === "done") return "h-led";
    if (state === "active") return "h-led pulse";
    if (state === "waiting") return "h-led warn";
    if (state === "error") return "h-led danger";
    return "h-led off";
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") store.cancelLogin();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && !login.busy && store.cancelLogin()}>
  <div class="h-modal" role="dialog" aria-modal="true" aria-labelledby="lg-title">
    <div class="m-head">
      <div><span class="h-tag">{t("CUENTA", "ACCOUNT")}</span><h2 id="lg-title">{t("Iniciar sesión con Microsoft", "Sign in with Microsoft")}</h2></div>
      <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={() => store.cancelLogin()}><Icon name="close" size={14} /></button>
    </div>

    {#if login.busy && !login.steps.microsoft}
      <p class="sub">{t("Se abrió la página oficial de Microsoft en tu navegador. Iniciá sesión ahí y volvé: Quark nunca ve tu contraseña.", "Microsoft's official page opened in your browser. Sign in there and come back: Quark never sees your password.")}</p>
    {/if}

    <div class="steps">
      {#each STEPS as s (s.key)}
        <div class:dim={!login.steps[s.key]}>
          <span class={led(login.steps[s.key])}></span>
          {s.label}
          {#if login.steps[s.key] === "waiting"}<span class="note">· {t("esperando la aprobación de Mojang", "waiting for Mojang's approval")}</span>{/if}
        </div>
      {/each}
    </div>

    {#if login.error}
      <p class="err">{login.error}</p>
    {:else if done && acc}
      {#if acc.status === "ready"}
        <p class="ok">{t(`Listo, ${acc.mcName ?? acc.gamertag}. Ya podés jugar con tu cuenta.`, `Done, ${acc.mcName ?? acc.gamertag}. You can play with your account now.`)}</p>
      {:else if acc.status === "pending_mojang"}
        <p class="sub">
          {t("Tu cuenta de Microsoft y Xbox quedó conectada", "Your Microsoft and Xbox account is connected")} (<b>{acc.gamertag}</b>). {t("Falta que Mojang apruebe a Quark: cuando lo haga, la cuenta se activa sola, sin volver a iniciar sesión.", "Mojang still has to approve Quark: when it does, the account turns on by itself, without signing in again.")}
        </p>
      {:else}
        <p class="err">{t(`La cuenta ${acc.gamertag} no tiene Minecraft: Java Edition.`, `The account ${acc.gamertag} doesn't own Minecraft: Java Edition.`)}</p>
      {/if}
    {/if}

    <div class="m-actions">
      {#if login.busy}
        <button class="btn-txt" onclick={() => store.cancelLogin()}>{t("Cancelar", "Cancel")}</button>
      {:else if login.error}
        <button class="btn-txt" onclick={() => store.cancelLogin()}>{t("Cerrar", "Close")}</button>
        <button class="h-primary wide" onclick={() => store.startLogin()}>{t("Probar de nuevo", "Try again")}</button>
      {:else}
        <button class="h-primary wide" onclick={() => (store.login = null)}>{t("Listo", "Done")}</button>
      {/if}
    </div>
  </div>
</div>

<style>
  .h-modal { width: 480px; padding: 22px; display: flex; flex-direction: column; gap: 16px; }
  .sub { font-size: 12.5px; line-height: 1.5; }
  .sub b { color: var(--text); }
  .steps { display: flex; flex-direction: column; gap: 8px; font-size: 12.5px; padding: 12px 14px; border-radius: 12px; background: var(--bg-deep); box-shadow: var(--shadow-sunken); }
  .steps div { display: flex; gap: 9px; align-items: center; transition: color var(--t-press) ease; }
  .steps .dim { color: var(--muted); }
  .steps .h-led { width: 7px; height: 7px; flex: none; }
  .note { color: var(--signal-warn); font-size: 11.5px; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; line-height: 1.45; }
  .ok { color: var(--accent-text); font-size: 12.5px; }
</style>
