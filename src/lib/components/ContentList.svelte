<script lang="ts">
  import { t } from "$lib/i18n.svelte";
  // Contenido de un perfil: activar, quitar, elegir versión y buscar/aplicar actualizaciones.
  import Icon from "./Icon.svelte";
  import { api, irisState, isCf, isLocal, shaderModFor, shaderModInstalled, type ShaderMod, modIconUrl, type MissingFile, type ContentItem, type ContentKind, type ContentUpdate, type Profile, type VersionOpt } from "$lib/api";
  import { loaderLabel, store } from "$lib/store.svelte";

  // `kind` = pestaña abierta (Mods · Resource packs · Shaders); ProfileView la usa para que
  // "Agregar contenido" abra Explorar en el mismo tipo.
  // `locked`: el perfil instala o juega; el backend rechaza cambios, así que se apagan acá.
  let { p, kind = $bindable("mod"), locked = false }: { p: Profile; kind?: ContentKind; locked?: boolean } = $props();

  const KIND_LABEL: Record<string, string> = { mod: "Mod", resourcepack: "Resource pack", shader: "Shader", datapack: "Data pack" };
  const KIND_TABS: { key: ContentKind; label: string }[] = [
    { key: "mod", label: "Mods" },
    { key: "resourcepack", label: "Resource packs" },
    { key: "shader", label: "Shaders" },
    { key: "datapack", label: "Data packs" },
  ];
  // Vanilla solo admite resource packs y data packs.
  const tabs = $derived(p.loader === "vanilla" ? KIND_TABS.filter((t) => t.key === "resourcepack" || t.key === "datapack") : KIND_TABS);
  const EMPTY: Record<ContentKind, string> = {
    get mod() { return t("Todavía no tiene mods. Buscalos en Explorar: las dependencias se instalan solas.", "No mods yet. Find them in Explore: dependencies install by themselves."); },
    get resourcepack() { return t("Todavía no tiene resource packs.", "No resource packs yet."); },
    get shader() { return t("Todavía no tiene shaders.", "No shaders yet."); },
    get datapack() { return t("Todavía no tiene data packs. Van dentro de un mundo: al instalar uno desde Explorar elegís cuál.", "No data packs yet. They go inside a world: you pick which one when installing from Explore."); },
  };
  /** Explicación del chip "Externo": de dónde sale y qué se pudo saber del archivo. */
  function externalNote(it: ContentItem): string {
    const known = it.title !== it.file.replace(/\.(jar|zip)$/, "");
    const who = known ? t(` Según el propio archivo es ${it.title}${it.versionNumber ? ` ${it.versionNumber}` : ""}${it.author ? `, de ${it.author}` : ""}.`, ` The file itself says it’s ${it.title}${it.versionNumber ? ` ${it.versionNumber}` : ""}${it.author ? `, by ${it.author}` : ""}.`) : "";
    return t(`Archivo copiado a mano a la carpeta: no se encontró en Modrinth ni en CurseForge, así que no tiene actualizaciones ni otras versiones.${who}`, `File copied into the folder by hand: it isn’t on Modrinth or CurseForge, so it has no updates or other versions.${who}`);
  }
  /** Identidad de una fila: el proyecto y, en un data pack, su mundo (puede estar en varios). */
  const key = (x: { projectId: string; world?: string | null }) => (x.world ? `${x.projectId}@${x.world}` : x.projectId);
  const count = (k: ContentKind) => items.filter((i) => i.kind === k).length;
  const pendingOf = (k: ContentKind) => (updates ? items.filter((i) => i.kind === k && updates![key(i)] && !updates![key(i)].blocked).length : 0);
  const CHANNEL: Record<string, string> = { beta: "Beta", get alpha() { return t("Alfa", "Alpha"); } };

  let items = $state<ContentItem[]>([]);
  /** Mods de un modpack de CurseForge que hay que bajar a mano. */
  let missing = $state<MissingFile[]>([]);
  let missAll = $state(false);
  async function loadMissing() {
    const id = p.id;
    try {
      const m = await api.packMissing(id);
      if (id !== p.id) return;
      // Alguno apareció (Quark lo tomó de Descargas o lo copiaron a mano): a Contenido.
      const found = m.length < missing.length;
      missing = m;
      if (found) load();
    } catch {
      /* sin aviso */
    }
  }
  /** Carpeta del mundo → nombre en el juego (para los data packs). */
  let worldNames = $state<Record<string, string>>({});
  let updates = $state<Record<string, ContentUpdate> | null>(null);
  let checking = $state(false);
  let busy = $state<Record<string, boolean>>({});
  let applyingAll = $state(false);
  let note = $state<string | null>(null);
  let filter = $state("");

  // Menú de versiones (uno abierto a la vez)
  let menuFor = $state<string | null>(null);
  let versions = $state<Record<string, VersionOpt[] | "error">>({});
  /** "Mostrar todas": también las versiones publicadas para otras versiones de Minecraft. */
  let showAll = $state(false);
  const vkey = (projectId: string) => `${projectId}:${showAll ? "all" : "mc"}`;

  async function loadVersions(projectId: string) {
    const k = vkey(projectId);
    if (versions[k] && versions[k] !== "error") return;
    try {
      versions[k] = await api.contentVersions(p.id, projectId, showAll);
    } catch {
      versions[k] = "error";
    }
  }

  async function toggleAll(projectId: string) {
    showAll = !showAll;
    await loadVersions(projectId);
  }

  // Todo lo de abajo es de la pestaña abierta.
  const ofKind = $derived(items.filter((i) => i.kind === kind));
  const list = $derived(ofKind.filter((i) => !filter.trim() || i.title.toLowerCase().includes(filter.trim().toLowerCase())));
  // Las bloqueadas (ninguna versión más nueva anda con los demás mods) no cuentan como pendientes.
  const pending = $derived(updates ? ofKind.filter((i) => updates![key(i)] && !updates![key(i)].blocked) : []);
  const blockedCount = $derived(updates ? ofKind.filter((i) => updates![key(i)]?.blocked).length : 0);
  const stable = $derived(pending.filter((i) => updates![key(i)].channel === "release"));

  // Shaders sin su mod (Iris; Oculus en Forge): quedan instalados pero el juego no los usa.
  const iris = $derived(irisState(items));
  /** El mod de shaders que sirve para este perfil (null: no hay para esta versión y cargador). */
  let shaderMod = $state<ShaderMod | null | undefined>(undefined);
  $effect(() => {
    const id = p.id;
    shaderMod = undefined;
    shaderModFor(p).then((m) => id === p.id && (shaderMod = m));
  });
  const installedMod = $derived(shaderModInstalled(items));
  const smName = $derived(installedMod?.name ?? shaderMod?.name ?? "Iris");
  let irisBusy = $state(false);
  async function fixIris() {
    irisBusy = true;
    note = null;
    try {
      if (iris === "off" && installedMod) {
        await api.contentToggle(p.id, installedMod.id, true);
        note = t(`${installedMod.name} activado.`, `${installedMod.name} enabled.`);
      } else if (shaderMod) {
        const m = shaderMod;
        const done = await api.modrinthInstall(p.id, m.id);
        const extra = done.filter((t) => !t.startsWith(m.name));
        note = extra.length ? t(`${m.name} instalado, con ${extra.join(", ")}.`, `${m.name} installed, with ${extra.join(", ")}.`) : t(`${m.name} instalado.`, `${m.name} installed.`);
      }
      await load();
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    } finally {
      irisBusy = false;
    }
  }

  async function load(first = false) {
    items = await api.contentList(p.id);
    if (first) loadMissing();
    if (items.some((i) => i.world)) {
      api.worldsList(p.id).then((v) => (worldNames = Object.fromEntries(v.worlds.map((w) => [w.folder, w.name])))).catch(() => {});
    }
    // Al abrir el perfil: la primera pestaña que tenga algo (o la única, en Vanilla).
    if (first || !tabs.some((t) => t.key === kind)) kind = tabs.find((t) => count(t.key) > 0)?.key ?? tabs[0].key;
    // Siempre (no mientras instala: el modpack todavía está escribiendo content.json):
    // - suma lo que está en disco y no en la lista (importado de otro launcher o copiado a mano),
    //   si Modrinth lo reconoce por su SHA-1;
    // - completa título, ícono, versión y autor de lo que trajo un modpack.
    if (!locked) {
      try {
        const before = items.length;
        items = await api.contentEnrich(p.id);
        if (first && items.length !== before) kind = tabs.find((t) => count(t.key) > 0)?.key ?? tabs[0].key;
      } catch {
        /* sin conexión: queda lo que había */
      }
    }
  }

  const MONTHS_ES = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
  const MONTHS_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  /** 2026-09-15 → "15 sep 2026" / "Sep 15, 2026" */
  function fecha(d: string | null): string {
    if (!d) return "";
    const [y, m, day] = d.split("-");
    const i = Number(m) - 1;
    return t(`${Number(day)} ${MONTHS_ES[i] ?? ""} ${y}`, `${MONTHS_EN[i] ?? ""} ${Number(day)}, ${y}`);
  }
  $effect(() => {
    void p.id;
    updates = null;
    checkedAt = null;
    load(true).then(() => {
      if (items.length) check();
    });
  });

  // Al terminar de instalar (o cerrar el juego) se relee: un modpack recién bajado aparece
  // completo sin tener que salir y volver a entrar.
  let wasLocked = false;
  $effect(() => {
    if (wasLocked && !locked) load();
    wasLocked = locked;
  });

  /** Al entrar se pide sin forzar: si la última comprobación es reciente (6 h) vuelve lo
   *  guardado al instante; si no, consulta Modrinth en segundo plano. El botón fuerza. */
  let checkedAt = $state<number | null>(null);
  async function check(force = false) {
    const id = p.id;
    checking = true;
    if (force) note = null;
    try {
      const c = await api.contentCheckUpdates(id, force);
      if (id !== p.id) return; // se cambió de perfil mientras tanto
      updates = Object.fromEntries(c.updates.map((u) => [key(u), u]));
      checkedAt = c.checkedAt;
    } catch (e) {
      // Sola (sin red) no molesta con un aviso; a pedido sí.
      if (force) store.banner = { kind: "warn", text: String(e) };
    } finally {
      checking = false;
    }
  }

  /** "hace 5 min", "hace 2 h"… para la última comprobación. */
  function hace(ms: number): string {
    const s = (Date.now() - ms) / 1000;
    if (s < 90) return t("recién", "just now");
    if (s < 3600) return t(`hace ${Math.round(s / 60)} min`, `${Math.round(s / 60)} min ago`);
    if (s < 86400) return t(`hace ${Math.round(s / 3600)} h`, `${Math.round(s / 3600)} h ago`);
    return t(`hace ${Math.round(s / 86400)} d`, `${Math.round(s / 86400)} d ago`);
  }

  /** `strict` = actualización ofrecida: si ahora choca (por algo que cambió después de comprobar), no se aplica. */
  async function setVersion(it: ContentItem, versionId: string, strict = false) {
    menuFor = null;
    if (versionId === it.versionId) return;
    busy[key(it)] = true;
    const prev = { id: it.versionId, number: it.versionNumber };
    try {
      const res = await api.contentSetVersion(p.id, it.projectId, versionId, strict, it.world ?? null);
      if (res.added.length) note = t(`${it.title} necesitaba ${res.added.join(", ")}: se instaló también.`, `${it.title} needed ${res.added.join(", ")}: it was installed too.`);
      if (res.warning) {
        store.banner = {
          kind: "warn",
          text: t(`${res.warning}. Puede que el juego no arranque.`, `${res.warning}. The game may not start.`),
          // Volver a la versión que estaba antes del cambio.
          action: {
            label: t(`Revertir a ${prev.number}`, `Revert to ${prev.number}`),
            run: async () => {
              const cur = items.find((i) => key(i) === key(it));
              if (cur) await setVersion(cur, prev.id);
            },
          },
        };
      }
      if (updates) {
        const u = updates[key(it)];
        if (u && u.versionId === versionId) delete updates[key(it)];
      }
      for (const k of Object.keys(versions)) if (k.startsWith(it.projectId + ":")) delete versions[k];
      await load();
    } catch (e) {
      store.banner = { kind: "warn", text: strict ? t(`${it.title} no se actualizó: ${e}. No se tocó nada.`, `${it.title} wasn’t updated: ${e}. Nothing was changed.`) : String(e) };
    } finally {
      busy[key(it)] = false;
    }
  }

  /** Una por una y en modo estricto: cada una se revisa contra lo que quedó después de las
   *  anteriores. Las que chocan se saltean (no se instalan) y se dice por qué. */
  async function updateAll() {
    applyingAll = true;
    let ok = 0;
    const skipped: string[] = [];
    for (const it of stable) {
      const u = updates?.[key(it)];
      if (!u) continue;
      busy[key(it)] = true;
      try {
        await api.contentSetVersion(p.id, it.projectId, u.versionId, true, it.world ?? null);
        if (updates) delete updates[key(it)];
        ok++;
      } catch (e) {
        skipped.push(`${it.title} (${e})`);
      } finally {
        busy[key(it)] = false;
      }
    }
    applyingAll = false;
    note = ok ? `${ok} ${ok === 1 ? "actualizado" : "actualizados"}.` : null;
    if (skipped.length) store.banner = { kind: "warn", text: t(`No se actualizaron para no romper el perfil: ${skipped.join("; ")}.`, `Not updated so the profile doesn’t break: ${skipped.join("; ")}.`) };
    await load();
    // Lo que quedó cambió: volver a comprobar contra el estado nuevo.
    if (ok) check(true);
  }

  async function openMenu(it: ContentItem) {
    if (menuFor === key(it)) {
      menuFor = null;
      return;
    }
    menuFor = key(it);
    await loadVersions(it.projectId);
  }

  async function toggle(it: ContentItem) {
    try {
      await api.contentToggle(p.id, it.projectId, !it.enabled, it.world ?? null);
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
    await load();
  }

  async function remove(it: ContentItem) {
    try {
      await api.contentRemove(p.id, it.projectId, it.world ?? null);
      if (updates) delete updates[key(it)];
    } catch (e) {
      store.banner = { kind: "warn", text: String(e) };
    }
    await load();
  }

  function onWindowClick(e: MouseEvent) {
    if (menuFor && !(e.target as Element).closest(".vsel")) menuFor = null;
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") menuFor = null;
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onKey} onfocus={() => missing.length && loadMissing()} />

<div class="bar">
  <div class="h-segment kinds" role="tablist">
    {#each tabs as tb (tb.key)}
      <button class="h-segment-btn" class:active={kind === tb.key} role="tab" aria-selected={kind === tb.key} onclick={() => { kind = tb.key; note = null; }}>
        {tb.label}<span class="n">{count(tb.key)}</span>{#if pendingOf(tb.key)}<span class="h-led" title={t(`${pendingOf(tb.key)} con actualización`, `${pendingOf(tb.key)} with an update`)}></span>{/if}
      </button>
    {/each}
  </div>
  <div class="spacer"></div>
  {#if items.length}
    <label class="h-search"><Icon name="search" size={13} /><input placeholder={t("Buscar en el perfil", "Search in profile")} bind:value={filter} /></label>
    {#if checkedAt && !checking}<span class="checked" title={t("Se vuelve a comprobar solo cada 6 horas", "Checked again by itself every 6 hours")}>{t("Revisado", "Checked")} {hace(checkedAt)}</span>{/if}
    <button class="btn-txt" disabled={checking || applyingAll} onclick={() => check(true)} title={t("Consultar ahora", "Check now")}>
      <Icon name="refresh" size={13} stroke={2} />{checking ? t("Buscando…", "Checking…") : t("Buscar actualizaciones", "Check for updates")}
    </button>
  {/if}
</div>

{#if missing.length}
  <div class="miss">
    <div class="miss-head">
      <Icon name="warn" size={14} />
      <span><b>{missing.length === 1 ? t("Falta 1 mod", "1 mod missing") : t(`Faltan ${missing.length} mods`, `${missing.length} mods missing`)}</b> · {t("sus autores no dejan bajarlos desde launchers. Bajalos de CurseForge: Quark los toma solo de tu carpeta Descargas.", "their authors don’t allow launcher downloads. Get them from CurseForge: Quark picks them up from your Downloads folder.")}</span>
      <span class="spacer"></span>
      <button class="btn-txt" onclick={loadMissing}><Icon name="refresh" size={13} />{t("Ya los bajé", "I got them")}</button>
    </div>
    {#each missAll ? missing : missing.slice(0, 5) as m (m.file)}
      <div class="miss-row">
        <span class="mt">{m.title}</span><span class="mf">{m.file}</span>
        <button class="btn-txt" onclick={() => api.openUrl(m.url)}><Icon name="external" size={12} />{t("Bajar", "Download")}</button>
      </div>
    {/each}
    {#if missing.length > 5}
      <button class="btn-txt more" onclick={() => (missAll = !missAll)}>{missAll ? t("Ver menos", "Show less") : t(`Ver todos (${missing.length - 5} más)`, `Show all (${missing.length - 5} more)`)}</button>
    {/if}
  </div>
{/if}

{#if locked}
  <p class="note">{t("Mientras el perfil se instala o el juego está abierto, el contenido no se puede cambiar.", "While the profile installs or the game is open, the content can’t be changed.")}</p>
{/if}

{#if kind === "shader" && p.loader !== "vanilla" && iris !== "ok"}
  <div class="iris">
    <Icon name="warn" size={14} />
    <span>
      {#if iris === "off"}{t(`${smName} está desactivado: los shaders no se van a ver.`, `${smName} is disabled: shaders won’t show.`)}
      {:else if shaderMod === null}{t(`Los shaders necesitan un mod de shaders, y no hay uno en Modrinth para ${loaderLabel(p)} ${p.mcVersion}.`, `Shaders need a shader mod, and Modrinth has none for ${loaderLabel(p)} ${p.mcVersion}.`)}
      {:else}{t(`Los shaders necesitan el mod ${smName}, y este perfil no lo tiene.`, `Shaders need the ${smName} mod, and this profile doesn’t have it.`)}{/if}
    </span>
    <span class="spacer"></span>
    {#if iris === "off" || shaderMod}
      <button class="btn-txt" disabled={irisBusy || locked} onclick={fixIris}>
        {#if iris === "off"}{irisBusy ? t("Activando…", "Enabling…") : t(`Activar ${smName}`, `Enable ${smName}`)}{:else}<Icon name="download" size={13} stroke={2} />{irisBusy ? t("Instalando…", "Installing…") : t(`Instalar ${smName}`, `Install ${smName}`)}{/if}
      </button>
    {/if}
  </div>
{/if}

{#if ofKind.length === 0}
  {#if note}<p class="note">{note}</p>{/if}
  <p class="sub">
    {p.loader === "vanilla" && kind === "resourcepack" ? t("Este perfil es Vanilla: se le pueden agregar resource packs y data packs. Para mods y shaders, creá un perfil con un cargador de mods (Fabric, Quilt, Forge o NeoForge).", "This profile is Vanilla: you can add resource packs and data packs. For mods and shaders, create a profile with a mod loader (Fabric, Quilt, Forge or NeoForge).") : EMPTY[kind]}
  </p>
{:else}
  <!-- Con la comprobación automática, "todo al día" lo dice el "Revisado hace…" de arriba. -->
  {#if updates && (pending.length || blockedCount)}
    <div class="upd-row" class:quiet={pending.length === 0}>
      <span class="h-led" class:off={pending.length === 0}></span>
      {#if pending.length === 0}
        <span>{blockedCount ? t("No hay actualizaciones que anden con tus mods.", "No updates work with your mods.") : t("Todo al día.", "All up to date.")}</span>
      {:else}
        <span>
          <b>{pending.length} {pending.length === 1 ? t("actualización", "update") : t("actualizaciones", "updates")}</b>
          <span class="muted"> · {pending.slice(0, 3).map((i) => i.title).join(", ")}{pending.length > 3 ? t(` y ${pending.length - 3} más`, ` and ${pending.length - 3} more`) : ""}</span>
        </span>
        {#if blockedCount}<span class="blk">{blockedCount} {t("sin versión compatible", "with no compatible version")}</span>{/if}
        <span class="spacer"></span>
        {#if stable.length}
          <button class="btn-txt" disabled={applyingAll || locked} onclick={updateAll}>
            {applyingAll ? t("Actualizando…", "Updating…") : stable.length === pending.length ? t("Actualizar todo", "Update all") : t(`Actualizar estables (${stable.length})`, `Update stable (${stable.length})`)}
          </button>
        {/if}
      {/if}
    </div>
  {/if}
  {#if note}<p class="note">{note}</p>{/if}

  <div class="head lbl"><span></span><span>{t("Nombre", "Name")}</span><span>{t("Autor", "Author")}</span><span>{t("Versión", "Version")}</span><span>{t("Publicada", "Published")}</span><span></span><span></span></div>
  <div class="mods">
    {#each list as it (key(it))}
      {@const up = updates?.[key(it)]}
      <div class="mod" class:off={!it.enabled} class:busy={busy[key(it)]}>
        {#if it.iconUrl}<img class="mico" src={isLocal(it.projectId) ? it.iconUrl : modIconUrl(it.projectId, it.iconUrl)} alt="" loading="lazy" />{:else}<div class="pico" style="--s:34px;--h:{(it.title.charCodeAt(0) * 37) % 360}">{it.title[0]}</div>{/if}
        <div class="mname">
          <div class="t">
            <span>{it.title}</span>
            {#if it.world}{@const wn = worldNames[it.world] ?? it.world}<span class="wchip" title={t(`Está en el mundo «${wn}»`, `It’s in the world “${wn}”`)}>{wn}</span>{/if}
            {#if it.offByVersion && !it.enabled}
              <span class="vmark" title={t(`Se apagó al cambiar de Minecraft ${it.offByVersion}: no tenía versión. Se vuelve a prender solo si un cambio de versión lo hace compatible.`, `Turned off when leaving Minecraft ${it.offByVersion}: it had no version. It turns back on by itself if a version change makes it compatible.`)}>{t("Apagado por versión", "Off by version")}</span>
            {:else if it.updatedOff && !it.enabled}
              <span class="vmark upd" title={t("El cambio de versión lo actualizó a una versión compatible. Sigue apagado, como lo tenías.", "The version change updated it to a compatible version. It’s still off, as you had it.")}>{t("Actualizado, apagado", "Updated, off")}</span>
            {/if}
            {#if isLocal(it.projectId)}
              <span class="ext" title={externalNote(it)}>{t("Externo", "External")}</span>
            {:else}
              <button class="web" title={isCf(it.projectId) ? t("Ver en CurseForge", "View on CurseForge") : t("Ver en Modrinth", "View on Modrinth")} aria-label={t(`Ver ${it.title} en la web`, `View ${it.title} on the web`)} onclick={() => api.openModrinth(it.projectId)}><Icon name="external" size={12} /></button>
            {/if}
          </div>
          {#if up?.blocked}
            <div class="mod-blk" title={t(`La más nueva (${up.blocked}). Quark no la ofrece para no romper el perfil.`, `The newest (${up.blocked}). Quark doesn’t offer it so the profile doesn’t break.`)}>
              <Icon name="warn" size={12} />{t("Sin actualización compatible", "No compatible update")}
            </div>
          {:else if up}
            <button class="mod-up" disabled={busy[key(it)] || locked} onclick={() => setVersion(it, up.versionId, true)} title={up.skipped ? t(`Actualizar a ${up.versionNumber}. Se salteó la ${up.skipped}.`, `Update to ${up.versionNumber}. Skipped ${up.skipped}.`) : t(`Actualizar a ${up.versionNumber}`, `Update to ${up.versionNumber}`)}>
              <span class="h-led"></span>{busy[key(it)] ? t("Actualizando…", "Updating…") : t(`Actualizar a ${up.versionNumber}`, `Update to ${up.versionNumber}`)}
              {#if CHANNEL[up.channel]}<span class="chan">{CHANNEL[up.channel]}</span>{/if}
            </button>
          {:else}
            <div class="sub small">{isLocal(it.projectId) && it.title !== it.file.replace(/\.(jar|zip)$/, "") ? it.file : `${KIND_LABEL[it.kind] ?? it.kind}${it.dependency ? t(" · dependencia", " · dependency") : ""}`}</div>
          {/if}
        </div>

        <span class="cell author" title={it.author ?? ""}>{it.author ?? "—"}</span>

        {#if isLocal(it.projectId)}
        <span class="cell vplain" title={t("Versión que dice el archivo", "Version stated by the file")}>{it.versionNumber || "—"}</span>
        {:else}
        <div class="h-select compact vsel">
          <button class="h-select-btn" class:open={menuFor === key(it)} disabled={busy[key(it)] || locked} onclick={() => openMenu(it)} title={t("Elegir versión", "Pick version")}>
            <span class="vtxt">{busy[key(it)] && !up ? t("Cambiando…", "Changing…") : it.versionNumber}</span>
            <span class="h-select-chev"><Icon name="chev" size={12} /></span>
          </button>
          {#if menuFor === key(it)}
            <div class="h-select-menu vmenu" role="listbox">
              <div class="vlist">
                {#if !versions[vkey(it.projectId)]}
                  <p class="sub pad">{t("Cargando versiones…", "Loading versions…")}</p>
                {:else if versions[vkey(it.projectId)] === "error"}
                  <p class="sub pad">{isCf(it.projectId) ? t("No se pudo consultar CurseForge.", "Couldn’t reach CurseForge.") : t("No se pudo consultar Modrinth.", "Couldn’t reach Modrinth.")}</p>
                {:else}
                  {@const vs = versions[vkey(it.projectId)] as VersionOpt[]}
                  {#each vs as v (v.id)}
                    <button class="h-select-opt" class:active={v.id === it.versionId} class:other={!v.compatible} role="option" aria-selected={v.id === it.versionId}
                      title={v.compatible ? "" : t(`Publicada para Minecraft ${v.gameVersions.join(", ")}: puede no andar en ${p.mcVersion}`, `Published for Minecraft ${v.gameVersions.join(", ")}: may not work on ${p.mcVersion}`)}
                      onclick={() => setVersion(it, v.id)}>
                      <span class="vnum">{v.versionNumber}</span>
                      {#if !v.compatible}<span class="mcv">MC {v.gameVersions[v.gameVersions.length - 1] ?? "?"}</span>{:else if CHANNEL[v.channel]}<span class="chan">{CHANNEL[v.channel]}</span>{:else}<span></span>{/if}
                      <span class="vdate">{v.date}</span>
                      {#if v.id === it.versionId}<Icon name="check" size={13} />{:else}<span></span>{/if}
                    </button>
                  {:else}
                    <p class="sub pad">{showAll ? t(`No hay versiones para ${loaderLabel(p)}.`, `No versions for ${loaderLabel(p)}.`) : t(`No hay otras versiones para ${p.mcVersion}.`, `No other versions for ${p.mcVersion}.`)}</p>
                  {/each}
                {/if}
              </div>
              <button class="vall" onclick={() => toggleAll(it.projectId)}>
                {showAll ? t(`Solo las de Minecraft ${p.mcVersion}`, `Only Minecraft ${p.mcVersion}`) : t("Mostrar todas las versiones", "Show all versions")}
              </button>
            </div>
          {/if}
        </div>
        {/if}

        <span class="cell date" title={it.published ?? ""}>{fecha(it.published) || "—"}</span>
        <button class="h-toggle" role="switch" aria-checked={it.enabled} aria-label={t(`Activar ${it.title}`, `Enable ${it.title}`)} disabled={locked} onclick={() => toggle(it)}></button>
        <button class="h-ghost-icon del" title={t("Quitar", "Remove")} aria-label={t(`Quitar ${it.title}`, `Remove ${it.title}`)} disabled={locked} onclick={() => remove(it)}><Icon name="trash" size={15} /></button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .bar { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin-bottom: 12px; }
  .bar .h-search { flex: 0 1 220px; padding: 5px 11px; }
  .checked { font-family: var(--font-hud); font-size: 10.5px; color: var(--muted); white-space: nowrap; }
  .kinds { flex: none; grid-auto-columns: auto; }
  .kinds .h-segment-btn { padding: 6px 13px; font-size: 12px; display: inline-flex; align-items: center; gap: 7px; }
  .kinds .n { font-family: var(--font-hud); font-size: 10px; opacity: .7; }
  .kinds .h-led { width: 6px; height: 6px; }
  .kinds .active .h-led { background: #fff; box-shadow: 0 0 6px rgba(255,255,255,.7); }
  .bar .h-search input { font-size: 12px; }
  .spacer { flex: 1; }
  .upd-row { display: flex; align-items: center; gap: 10px; padding: 10px 12px; margin-bottom: 12px; border-radius: 12px; background: rgba(var(--accent-rgb), .08); border: 1px solid rgba(var(--accent-rgb), .25); font-size: 12px; }
  .upd-row.quiet { background: rgba(255,255,255,.03); border-color: var(--line); color: var(--muted); }
  .iris { display: flex; align-items: center; gap: 10px; padding: 8px 8px 8px 12px; margin-bottom: 12px; border-radius: 12px; background: color-mix(in srgb, var(--signal-warn) 7%, transparent); border: 1px solid color-mix(in srgb, var(--signal-warn) 30%, transparent); font-size: 12px; color: var(--signal-warn); }
  .iris span:not(.spacer) { color: var(--text); }
  .miss { display: flex; flex-direction: column; gap: 2px; padding: 8px 8px 8px 12px; margin-bottom: 12px; border-radius: 12px; background: color-mix(in srgb, var(--signal-warn) 7%, transparent); border: 1px solid color-mix(in srgb, var(--signal-warn) 30%, transparent); font-size: 12px; }
  .miss-head { display: flex; align-items: center; gap: 10px; color: var(--signal-warn); }
  .miss-head span:not(.spacer) { color: var(--text); }
  .miss-row { display: flex; align-items: center; gap: 10px; padding: 3px 0 3px 24px; }
  .mt { font-weight: 600; }
  .miss .more { align-self: flex-start; margin-left: 24px; font-size: 11.5px; }
  .mf { color: var(--muted); font-size: 11px; flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .note { font-size: 12px; color: var(--accent-text); margin: -4px 0 10px; }

  .head, .mod { display: grid; grid-template-columns: 34px minmax(130px, 1fr) minmax(70px, 120px) 180px 86px 36px 30px; align-items: center; gap: 12px; }
  .cell { font-size: 11.5px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .cell.date { font-family: var(--font-hud); font-size: 10.5px; }
  .blk { font-size: 11px; color: #fde68a; }
  .mod-blk { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; font-weight: 600; color: #fde68a; white-space: nowrap; overflow: hidden; }
  .head { padding: 0 10px 6px; }
  .mods { display: flex; flex-direction: column; gap: 2px; }
  .mod { padding: 7px 10px; border-radius: var(--r-md); transition: opacity 140ms ease; }
  .mod:hover { background: rgba(255,255,255,.035); }
  .mod.off { opacity: .5; }
  .mod.busy { opacity: .7; }
  .mico { width: 34px; height: 34px; border-radius: 9px; object-fit: cover; background: rgba(255,255,255,.04); }
  .mname { font-size: 12.5px; font-weight: 600; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .t { display: flex; align-items: center; gap: 6px; min-width: 0; }
  .t span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .t > span:first-child { min-width: 60px; }
  .web { width: 20px; height: 20px; display: grid; place-items: center; padding: 0; border-radius: 6px; color: var(--muted); opacity: 0; transition: opacity 140ms ease; flex: none; }
  .mod:hover .web, .web:focus-visible { opacity: 1; }
  .web:hover { color: var(--accent-text); background: rgba(255,255,255,.06); }
  .small { font-size: 11px; font-weight: 400; }
  .vmark { flex: 0 1 auto; min-width: 0; font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; padding: 1px 7px; border-radius: var(--r-pill); color: var(--signal-warn); background: rgba(245,184,75,.1); border: 1px solid rgba(245,184,75,.35); cursor: help; white-space: nowrap; max-width: 45%; overflow: hidden; text-overflow: ellipsis; }
  .vmark.upd { color: var(--accent-text); background: rgba(var(--accent-rgb), .1); border-color: rgba(var(--accent-rgb), .35); }
  .ext { flex: none; font-family: var(--font-hud); font-size: 9.5px; letter-spacing: .06em; text-transform: uppercase; padding: 1px 7px; border-radius: var(--r-pill); color: var(--signal-ai-text); background: color-mix(in srgb, var(--signal-ai) 10%, transparent); border: 1px solid color-mix(in srgb, var(--signal-ai) 35%, transparent); cursor: help; }
  .vplain { font-family: var(--font-hud); font-size: 10.5px; padding-left: 10px; }
  .t .wchip { flex: none; max-width: 140px; font-size: 10px; font-weight: 600; padding: 1px 7px; border-radius: var(--r-pill); color: var(--muted); background: rgba(255,255,255,.05); border: 1px solid var(--line-soft); }
  .mod-up { display: inline-flex; align-items: center; gap: 6px; font-size: 11px; font-weight: 600; color: var(--accent-text); padding: 0; align-self: flex-start; white-space: nowrap; max-width: 100%; overflow: hidden; }
  .mod-up .h-led, .mod-up .chan { flex: none; }
  .mod-up:hover:not(:disabled) { text-decoration: underline; }
  .mod-up .h-led { width: 6px; height: 6px; }
  .chan { font-size: 9.5px; font-weight: 700; padding: 0 6px; border-radius: var(--r-pill); color: #fde68a; background: rgba(245,184,75,.12); border: 1px solid rgba(245,184,75,.3); }

  .vsel { min-width: 0; }
  .vsel .h-select-btn { width: 100%; justify-content: space-between; }
  .vtxt { font-family: var(--font-hud); font-size: 10.5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; }
  .vmenu { left: auto; right: 0; width: 360px; max-height: none; overflow: hidden; display: flex; flex-direction: column; padding: 5px; }
  .vlist { max-height: 340px; overflow-y: auto; }
  .vall { margin-top: 4px; padding: 8px 10px; border-top: 1px solid var(--line-soft); font-size: 11.5px; font-weight: 600; color: var(--accent-text); text-align: left; }
  .vall:hover { background: rgba(255,255,255,.04); }
  .other .vnum { color: var(--muted); }
  .mcv { font-family: var(--font-hud); font-size: 9.5px; padding: 0 6px; border-radius: var(--r-pill); color: #fde68a; background: rgba(245,184,75,.1); border: 1px solid rgba(245,184,75,.28); white-space: nowrap; }
  .vmenu .h-select-opt { display: grid; grid-template-columns: 1fr auto auto 14px; gap: 10px; }
  .vnum { font-family: var(--font-hud); font-size: 11px; overflow: hidden; text-overflow: ellipsis; }
  .vdate { font-family: var(--font-hud); font-size: 10px; color: var(--muted); }
  .pad { padding: 10px; }
  .del { width: 28px; height: 28px; border-radius: 8px; opacity: 0; }
  .mod:hover .del, .del:focus-visible { opacity: 1; }
</style>
