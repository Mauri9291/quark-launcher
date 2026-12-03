<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // "¿Dónde lo instalo?": al instalar algo desde Explorar se elige el perfil. Arriba los perfiles
  // compatibles (misma versión de Minecraft y cargador que publica el proyecto), abajo un perfil
  // nuevo armado para eso, y al final los que no sirven, con el motivo.
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { api, IRIS_ID, irisState, type ContentKind, type Hit, type Profile } from "$lib/api";
  import { LOADER_NAMES, loaderLabel, store } from "$lib/store.svelte";
  import { onMount } from "svelte";

  let { hit, kind, contextId = null, preferLoader = null, onclose }: {
    hit: Hit;
    kind: ContentKind;
    /** El perfil desde el que se abrió Explorar: va primero. */
    contextId?: string | null;
    /** El cargador del filtro de Explorar, para el perfil nuevo. */
    preferLoader?: string | null;
    onclose: () => void;
  } = $props();

  let compat = $state<Record<string, string[]> | null>(null);
  let error = $state<string | null>(null);
  /** Perfil → "missing" | "off" | "ok" de Iris, y si el proyecto ya está. */
  let pstate = $state<Record<string, { has: boolean; iris: "ok" | "off" | "missing" }>>({});
  let busy = $state<Record<string, boolean>>({});
  let done = $state<Record<string, string>>({});
  let showOff = $state(false);
  let creating = $state(false);

  const SHADER_LOADERS = ["iris", "optifine", "canvas"];

  onMount(() => {
    store.loadManifest();
    api.modrinthCompat(hit.projectId).then((c) => (compat = c), (e) => (error = String(e)));
    for (const p of store.profiles) {
      api.contentList(p.id).then((list) => (pstate[p.id] = { has: list.some((i) => i.projectId === hit.projectId), iris: irisState(list) })).catch(() => {});
    }
  });

  /** Versiones de Minecraft con las que anda el proyecto en un cargador de Quark. */
  function versionsFor(loader: string): string[] {
    if (!compat) return [];
    if (kind === "resourcepack") return Object.values(compat).flat();
    if (kind === "shader") return SHADER_LOADERS.flatMap((l) => compat![l] ?? []);
    // Quilt carga también los mods de Fabric.
    return loader === "quilt" ? [...(compat.quilt ?? []), ...(compat.fabric ?? [])] : (compat[loader] ?? []);
  }

  /** Por qué no sirve un perfil (null = sirve). */
  function reason(p: Profile): string | null {
    if (kind !== "resourcepack" && p.loader === "vanilla") return t("Es Vanilla: necesita un cargador de mods", "It’s Vanilla: needs a mod loader");
    if (kind === "mod" && versionsFor(p.loader).length === 0) return t(`No hay versión para ${LOADER_NAMES[p.loader] ?? p.loader}`, `No version for ${LOADER_NAMES[p.loader] ?? p.loader}`);
    if (!versionsFor(p.loader).includes(p.mcVersion)) return t(`No hay versión para Minecraft ${p.mcVersion}`, `No version for Minecraft ${p.mcVersion}`);
    return null;
  }

  const ordered = $derived([...store.profiles].sort((a, b) => (a.id === contextId ? -1 : b.id === contextId ? 1 : 0)));
  const fits = $derived(compat ? ordered.filter((p) => !reason(p)) : []);
  const misfits = $derived(compat ? ordered.filter((p) => !!reason(p)) : []);

  // Perfil nuevo: el cargador del filtro si sirve, si no Fabric, NeoForge, Forge, Quilt; la
  // versión de Minecraft más nueva (estable) que tenga el proyecto con ese cargador.
  const suggestion = $derived.by(() => {
    if (!compat || !store.manifest) return null;
    const releases = store.manifest.versions.filter((v) => v.kind === "release").map((v) => v.id);
    const loaders = kind === "resourcepack" ? ["vanilla"] : kind === "shader" ? ["fabric"] : [preferLoader, "fabric", "neoforge", "forge", "quilt"].filter((l): l is string => !!l);
    for (const l of loaders) {
      const vs = versionsFor(l);
      const mc = releases.find((r) => vs.includes(r));
      if (mc) return { loader: l, mc };
    }
    return null;
  });

  async function installTo(p: Profile) {
    busy[p.id] = true;
    try {
      // Los shaders no se ven sin Iris: se instala (o activa) junto con el shader.
      const s = pstate[p.id];
      const extra: string[] = [];
      if (kind === "shader" && p.loader !== "forge" && s?.iris !== "ok") {
        if (s?.iris === "off") await api.contentToggle(p.id, IRIS_ID, true);
        else extra.push(...(await api.modrinthInstall(p.id, IRIS_ID)));
      }
      const got = await api.modrinthInstall(p.id, hit.projectId);
      const others = [...extra, ...got].filter((x) => x !== hit.title);
      done[p.id] = others.length ? t(`Instalado, con ${others.join(", ")}`, `Installed, with ${others.join(", ")}`) : t("Instalado", "Installed");
      pstate[p.id] = { has: true, iris: kind === "shader" ? "ok" : (s?.iris ?? "missing") };
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      busy[p.id] = false;
    }
  }

  async function createAndInstall() {
    const s = suggestion;
    if (!s || creating) return;
    creating = true;
    try {
      const p = await api.createProfile(`${LOADER_NAMES[s.loader]} ${s.mc}`, s.mc, s.loader);
      await store.refresh();
      pstate[p.id] = { has: false, iris: "missing" };
      await installTo(p);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      creating = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="h-modal-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="h-modal it" role="dialog" aria-modal="true" aria-labelledby="it-title">
    <div class="m-head">
      <div class="head-l">
        {#if hit.iconUrl}<img class="hico" src={hit.iconUrl} alt="" />{/if}
        <div><span class="h-tag">{t("INSTALAR", "INSTALL")}</span><h2 id="it-title">{t(`¿Dónde instalo ${hit.title}?`, `Where should ${hit.title} go?`)}</h2></div>
      </div>
      <button class="h-ghost-icon" aria-label={t("Cerrar", "Close")} onclick={onclose}><Icon name="close" size={14} /></button>
    </div>

    <div class="body">
      {#if error}
        <p class="err">{error}</p>
      {:else if !compat}
        <p class="sub">{t("Viendo con qué versiones anda…", "Checking which versions it supports…")}</p>
      {:else}
        <span class="lbl">{t("Perfiles compatibles", "Compatible profiles")}</span>
        {#each fits as p (p.id)}
          {@const s = pstate[p.id]}
          <div class="prow">
            <ProfileIcon {p} size={34} radius={9} />
            <div class="pmeta">
              <span class="pname">{p.name}{#if p.id === contextId}<span class="here">{t("desde acá", "from here")}</span>{/if}</span>
              <span class="psub">{p.mcVersion} · {loaderLabel(p)}{#if kind === "shader" && p.loader !== "forge" && s && s.iris !== "ok"} · {t("se instala Iris también", "Iris gets installed too")}{/if}</span>
            </div>
            {#if done[p.id]}
              <span class="ok"><Icon name="check" size={13} />{done[p.id]}</span>
            {:else if s?.has}
              <span class="h-chip">{t("Ya está", "Already there")}</span>
            {:else}
              <button class="btn-txt" disabled={busy[p.id] || store.task(p.id).state !== "stopped"} onclick={() => installTo(p)}>
                <Icon name="download" size={13} stroke={2} />{busy[p.id] ? t("Instalando…", "Installing…") : t("Instalar", "Install")}
              </button>
            {/if}
          </div>
        {:else}
          <p class="sub none">{t("Ninguno de tus perfiles sirve para esto.", "None of your profiles fit this.")}</p>
        {/each}

        {#if suggestion}
          <div class="prow new">
            <span class="nico"><Icon name="plus" size={16} /></span>
            <div class="pmeta">
              <span class="pname">{t("Perfil nuevo", "New profile")}</span>
              <span class="psub">{suggestion.mc} · {LOADER_NAMES[suggestion.loader]}{kind === "shader" ? ` ${t("con Iris", "with Iris")}` : ""}</span>
            </div>
            <button class="btn-txt" disabled={creating} onclick={createAndInstall}><Icon name="plus" size={13} stroke={2} />{creating ? t("Creando…", "Creating…") : t("Crear e instalar", "Create and install")}</button>
          </div>
        {/if}

        {#if misfits.length}
          <button class="more" onclick={() => (showOff = !showOff)}>
            <Icon name="chev" size={12} />{t(`No compatibles (${misfits.length})`, `Not compatible (${misfits.length})`)}
          </button>
          {#if showOff}
            {#each misfits as p (p.id)}
              <div class="prow off">
                <ProfileIcon {p} size={34} radius={9} />
                <div class="pmeta">
                  <span class="pname">{p.name}</span>
                  <span class="psub">{p.mcVersion} · {loaderLabel(p)} · {reason(p)}</span>
                </div>
              </div>
            {/each}
          {/if}
        {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .it { width: 520px; max-width: calc(100vw - 40px); max-height: min(620px, calc(100vh - 60px)); padding: 20px 22px; display: flex; flex-direction: column; gap: 14px; }
  .head-l { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .head-l h2 { font-size: 16px; }
  .hico { width: 40px; height: 40px; border-radius: 11px; object-fit: cover; box-shadow: 0 6px 14px rgba(0,0,0,.45); }
  .body { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 4px; margin: 0 -6px; padding: 0 6px; }
  .lbl { font-family: var(--font-hud); font-size: 10px; letter-spacing: .1em; text-transform: uppercase; color: var(--muted); margin-bottom: 4px; }
  .prow { display: grid; grid-template-columns: 34px 1fr auto; gap: 12px; align-items: center; padding: 8px; border-radius: 11px; }
  .prow:hover { background: rgba(255,255,255,.035); }
  .prow.off { opacity: .55; }
  .prow.off:hover { background: none; }
  .prow.new { margin-top: 6px; border: 1px dashed var(--line); }
  .nico { width: 34px; height: 34px; border-radius: 9px; display: grid; place-items: center; color: var(--accent-text); background: rgba(var(--accent-rgb), .12); }
  .pmeta { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .pname { font-size: 13px; font-weight: 700; display: flex; align-items: center; gap: 8px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .psub { font-size: 11.5px; color: var(--muted); }
  .here { font-family: var(--font-hud); font-size: 9px; letter-spacing: .08em; text-transform: uppercase; color: var(--accent-text); font-weight: 400; }
  .ok { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--accent-text); max-width: 200px; text-align: right; }
  .more { display: inline-flex; align-items: center; gap: 6px; align-self: flex-start; margin-top: 8px; font-size: 12px; color: var(--muted); }
  .more:hover { color: var(--text); }
  .none { padding: 6px 8px; }
  .err { color: var(--signal-danger-text); font-size: 12.5px; }
  .btn-txt:disabled { opacity: .5; cursor: default; }
</style>
