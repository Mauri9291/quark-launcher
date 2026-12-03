<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // "¿Dónde lo instalo?": al instalar algo desde Explorar se elige el perfil. Arriba los perfiles
  // compatibles (misma versión de Minecraft y cargador que publica el proyecto), abajo un perfil
  // nuevo armado para eso, y al final los que no sirven, con el motivo.
  // Data packs: si el proyecto también sale como mod para el cargador del perfil, entra como mod
  // (anda en todos los mundos); si no, va dentro de un mundo que se elige en la fila.
  import Icon from "./Icon.svelte";
  import ProfileIcon from "./ProfileIcon.svelte";
  import { api, irisState, shaderModFor, shaderModInstalled, type ShaderMod, type ContentKind, type Hit, type Profile, type World } from "$lib/api";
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
  /** Perfil → si el proyecto ya está (fuera de un mundo), en qué mundos está (data packs), y el
   *  estado de su mod de shaders ("missing" | "off" | "ok", y cuál está instalado). */
  let pstate = $state<Record<string, { has: boolean; worlds: string[]; iris: "ok" | "off" | "missing"; sm: ShaderMod | null }>>({});
  /** Shaders: el mod de shaders que sirve en cada perfil (Iris u Oculus; null = ninguno). */
  let shaderFor = $state<Record<string, ShaderMod | null>>({});
  /** Data packs: mundos de cada perfil y el elegido. */
  let worlds = $state<Record<string, World[]>>({});
  let worldPick = $state<Record<string, string>>({});
  let worldMenu = $state<string | null>(null);
  let busy = $state<Record<string, boolean>>({});
  let done = $state<Record<string, string>>({});
  let showOff = $state(false);
  let creating = $state(false);

  const SHADER_LOADERS = ["iris", "optifine", "canvas"];

  onMount(() => {
    store.loadManifest();
    api.modrinthCompat(hit.projectId).then((c) => (compat = c), (e) => (error = String(e)));
    for (const p of store.profiles) {
      const lists = api.contentList(p.id).then((list) => {
        const mine = list.filter((i) => i.projectId === hit.projectId);
        pstate[p.id] = { has: mine.some((i) => !i.world), worlds: mine.flatMap((i) => (i.world ? [i.world] : [])), iris: irisState(list), sm: shaderModInstalled(list) };
      }).catch(() => {});
      if (kind === "shader") shaderModFor(p).then((m) => (shaderFor[p.id] = m));
      if (kind === "datapack") {
        api.worldsList(p.id).then(async (v) => {
          const ws = [...v.worlds].sort((a, b) => b.lastPlayed - a.lastPlayed);
          worlds[p.id] = ws;
          await lists;
          // El más reciente que todavía no lo tenga.
          const taken = pstate[p.id]?.worlds ?? [];
          worldPick[p.id] = (ws.find((w) => !taken.includes(w.folder)) ?? ws[0])?.folder;
        }).catch(() => (worlds[p.id] = []));
      }
    }
  });

  /** Versiones de Minecraft con las que anda el proyecto en un cargador de Quark. */
  function versionsFor(loader: string): string[] {
    if (!compat) return [];
    if (kind === "resourcepack") return Object.values(compat).flat();
    if (kind === "shader") return SHADER_LOADERS.flatMap((l) => compat![l] ?? []);
    // Mods (y data packs que salen como mod). Quilt carga también los mods de Fabric.
    if (loader === "vanilla") return [];
    return loader === "quilt" ? [...(compat.quilt ?? []), ...(compat.fabric ?? [])] : (compat[loader] ?? []);
  }

  /** Data pack que entra como mod en este perfil (anda en todos los mundos). */
  const asMod = (p: Profile) => kind === "datapack" && versionsFor(p.loader).includes(p.mcVersion);
  /** Data pack que va dentro de un mundo. */
  const inWorld = (p: Profile) => kind === "datapack" && !asMod(p);
  const worldName = (p: Profile, folder?: string) => worlds[p.id]?.find((w) => w.folder === folder)?.name ?? folder ?? "";

  /** Por qué no sirve un perfil (null = sirve). */
  /** Data pack que ya está en todos los mundos del perfil. */
  const everyWorld = (p: Profile) => !!worlds[p.id]?.length && worlds[p.id].every((w) => pstate[p.id]?.worlds.includes(w.folder));
  /** Shaders: el mod que hay que sumar (null si ya hay uno activo o apagado, o si no hay ninguno). */
  const shaderToAdd = (p: Profile) => (kind === "shader" && pstate[p.id]?.iris === "missing" ? shaderFor[p.id] ?? null : null);

  function reason(p: Profile): string | null {
    if (kind === "shader" && p.loader !== "vanilla" && pstate[p.id]?.iris === "missing" && shaderFor[p.id] === null) {
      return t(`No hay mod de shaders para ${LOADER_NAMES[p.loader] ?? p.loader} ${p.mcVersion}`, `No shader mod for ${LOADER_NAMES[p.loader] ?? p.loader} ${p.mcVersion}`);
    }
    if (kind === "datapack") {
      if (asMod(p)) return null;
      if (!(compat?.datapack ?? []).includes(p.mcVersion)) return t(`No hay versión para Minecraft ${p.mcVersion}`, `No version for Minecraft ${p.mcVersion}`);
      if (worlds[p.id]?.length === 0) return t("Todavía no tiene mundos: entrá al juego y creá uno", "No worlds yet: play and create one");
      return null;
    }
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
    // Un perfil nuevo no tiene mundos: para un data pack solo sirve si también sale como mod.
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
      // Los shaders no se ven sin su mod (Iris; Oculus en Forge): se instala (o activa) con el shader.
      const s = pstate[p.id];
      const extra: string[] = [];
      if (kind === "shader" && s?.iris === "off" && s.sm) await api.contentToggle(p.id, s.sm.id, true);
      const add = shaderToAdd(p);
      if (add) extra.push(...(await api.modrinthInstall(p.id, add.id)));
      const world = inWorld(p) ? worldPick[p.id] : null;
      if (inWorld(p) && !world) throw t("Elegí un mundo", "Pick a world");
      const got = await api.modrinthInstall(p.id, hit.projectId, world);
      const others = [...extra, ...got].filter((x) => x !== hit.title);
      done[p.id] = world ? t(`Instalado en ${worldName(p, world)}`, `Installed in ${worldName(p, world)}`) : others.length ? t(`Instalado, con ${others.join(", ")}`, `Installed, with ${others.join(", ")}`) : t("Instalado", "Installed");
      pstate[p.id] = {
        has: s?.has || !world,
        worlds: world ? [...(s?.worlds ?? []), world] : (s?.worlds ?? []),
        iris: kind === "shader" ? "ok" : (s?.iris ?? "missing"),
        sm: add ?? s?.sm ?? null,
      };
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
      pstate[p.id] = { has: false, worlds: [], iris: "missing", sm: null };
      shaderFor[p.id] = kind === "shader" ? await shaderModFor(p) : null;
      await installTo(p);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      creating = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    if (worldMenu) worldMenu = null;
    else onclose();
  }
</script>

<svelte:window onkeydown={onKey} onclick={(e) => worldMenu && !(e.target as Element).closest(".wsel") && (worldMenu = null)} />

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
              <span class="psub">{p.mcVersion} · {loaderLabel(p)}{#if shaderToAdd(p)} · {t(`se instala ${shaderToAdd(p)?.name} también`, `${shaderToAdd(p)?.name} gets installed too`)}{:else if kind === "shader" && s?.iris === "off"} · {t(`se activa ${s.sm?.name ?? "el mod de shaders"}`, `${s.sm?.name ?? "the shader mod"} gets enabled`)}{/if}{#if asMod(p)} · {t("como mod, anda en todos los mundos", "as a mod, works in every world")}{/if}</span>
            </div>
            {#if done[p.id]}
              <span class="ok"><Icon name="check" size={13} />{done[p.id]}</span>
            {:else if inWorld(p) ? everyWorld(p) : s?.has}
              <span class="h-chip">{inWorld(p) ? (worlds[p.id].length === 1 ? t(`Ya está en ${worldName(p, worlds[p.id][0].folder)}`, `Already in ${worldName(p, worlds[p.id][0].folder)}`) : t("Ya está en todos los mundos", "Already in every world")) : t("Ya está", "Already there")}</span>
            {:else}
              <span class="act">
              {#if inWorld(p)}
                <div class="h-select compact wsel">
                  <button class="h-select-btn" class:open={worldMenu === p.id} disabled={!worlds[p.id]} onclick={() => (worldMenu = worldMenu === p.id ? null : p.id)} title={t("Mundo donde va el data pack", "World the data pack goes in")}>
                    <span class="wtxt">{worlds[p.id] ? worldName(p, worldPick[p.id]) : t("Mundos…", "Worlds…")}</span><span class="h-select-chev"><Icon name="chev" size={12} /></span>
                  </button>
                  {#if worldMenu === p.id}
                    <div class="h-select-menu wmenu" role="listbox">
                      {#each worlds[p.id] ?? [] as w (w.folder)}
                        {@const there = s?.worlds.includes(w.folder)}
                        <button class="h-select-opt" class:active={w.folder === worldPick[p.id]} role="option" aria-selected={w.folder === worldPick[p.id]} disabled={there} title={there ? t("Ya está en este mundo", "Already in this world") : ""} onclick={() => { worldPick[p.id] = w.folder; worldMenu = null; }}>
                          <span>{w.name}</span>{#if there}<span class="wthere">{t("ya está", "there")}</span>{:else if w.folder === worldPick[p.id]}<Icon name="check" size={13} />{:else}<span></span>{/if}
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
              <button class="btn-txt" disabled={busy[p.id] || store.task(p.id).state !== "stopped"} onclick={() => installTo(p)}>
                <Icon name="download" size={13} stroke={2} />{busy[p.id] ? t("Instalando…", "Installing…") : t("Instalar", "Install")}
              </button>
              </span>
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

        {#if kind === "datapack" && !suggestion}
          <p class="sub none">{t("Un perfil nuevo no sirve todavía: los data packs van dentro de un mundo, y un perfil nuevo no tiene. Creá el perfil, entrá al juego, armá un mundo y volvé.", "A new profile won’t do yet: data packs go inside a world, and a new profile has none. Create the profile, play, make a world and come back.")}</p>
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
  .act { display: flex; align-items: center; gap: 8px; }
  .wsel { position: relative; width: 150px; }
  .wsel .h-select-btn { width: 100%; justify-content: space-between; }
  .wtxt { font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .wmenu { left: 0; right: auto; min-width: 100%; width: max-content; max-width: 240px; max-height: 220px; overflow-y: auto; z-index: 40; }
  .wmenu .h-select-opt:disabled { opacity: .5; cursor: default; }
  .wthere { font-family: var(--font-hud); font-size: 9.5px; color: var(--muted); text-transform: uppercase; }
  .wmenu .h-select-opt { display: grid; grid-template-columns: 1fr 14px; gap: 10px; font-size: 12.5px; }
  .btn-txt:disabled { opacity: .5; cursor: default; }
</style>
