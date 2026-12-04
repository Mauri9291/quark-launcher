//! Cambiar la versión de Minecraft de un perfil común (no de modpack).
//!
//! `plan` revisa todo sin tocar nada: versión del cargador, qué contenido tiene versión para la
//! nueva versión de Minecraft, qué se apaga (y por qué), Java y mundos a copiar. `apply` (abajo)
//! copia los mundos, baja lo nuevo y cambia los archivos con vuelta atrás si algo falla.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::fabricmeta::{self, ModMeta};
use super::modrinth::{self, Item};
use super::paths::Paths;
use super::profiles::{self, Profile};
use super::{curseforge, local, worlds};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// project_id del registro o id local (`local:<tipo>:<archivo>`).
    pub id: String,
    pub world: Option<String>,
    pub title: String,
    pub kind: String,
    /// Versión instalada (como se muestra).
    pub from: String,
    /// Versión nueva (como se muestra), si la hay.
    pub to: Option<String>,
    /// Id de la versión nueva (Modrinth: version id; CurseForge: file id).
    pub to_id: Option<String>,
    /// Por qué queda desactivado: "sin versión para X" · "no declara versión" · "necesita <título>".
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VPlan {
    pub profile_id: String,
    pub from_mc: String,
    pub to_mc: String,
    pub downgrade: bool,
    pub loader: String,
    pub loader_from: Option<String>,
    pub loader_to: Option<String>,
    /// Java fijado en el perfil que no alcanza para la versión nueva: vuelve a "el que pide Minecraft".
    pub java_reset: Option<u32>,
    pub java_needed: u32,
    /// Activos con versión nueva.
    pub update: Vec<Change>,
    /// Apagados por un cambio de versión anterior que vuelven a ser compatibles.
    pub reenable: Vec<Change>,
    /// Apagados a mano que tienen versión nueva (se actualizan, siguen apagados).
    pub updated_off: Vec<Change>,
    /// Resource packs sin versión declarada: quedan activos.
    pub maybe_broken: Vec<Change>,
    /// Quedan desactivados.
    pub disable: Vec<Change>,
    /// Ya compatibles, sin cambios (para el resumen; también los usa `apply` para los choques).
    pub keep: Vec<Change>,
    pub worlds: usize,
    pub worlds_bytes: u64,
    /// Firma de `content.json` al armar el plan: si cambió, `apply` pide revisar de nuevo.
    /// (Texto: un u64 en JSON pierde precisión en JavaScript.)
    pub content_sig: String,
}

/// Lo que se necesita de cada versión candidata.
#[derive(Debug, Clone)]
struct Cand {
    id: String,
    label: String,
}

/// En qué lista termina cada ítem.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bucket {
    Keep,
    Update,
    Reenable,
    UpdatedOff,
    MaybeBroken,
    Disable,
    /// Apagado sin versión: no se lista.
    Skip,
}

/// Un ítem en el plan, con sus metadatos de mod (si es un jar que se pudo leer).
#[derive(Debug, Clone)]
struct Entry {
    change: Change,
    bucket: Bucket,
    meta: Option<ModMeta>,
}

/// Mods que quedan activos y dependen de uno que se apaga (y que ningún activo provee): se apagan
/// también, con "necesita <título>". Se repite hasta que no cambie nada.
fn cascade(entries: &mut [Entry]) {
    let active = |b: Bucket| matches!(b, Bucket::Keep | Bucket::Update | Bucket::Reenable);
    loop {
        // id (o provides) → título, de lo que queda activo y de lo que se apaga.
        let mut on: HashSet<String> = HashSet::new();
        let mut off: HashMap<String, String> = HashMap::new();
        for e in entries.iter() {
            let Some(m) = &e.meta else { continue };
            let ids = std::iter::once(&m.id).chain(m.provides.iter());
            if active(e.bucket) {
                on.extend(ids.cloned());
            } else if e.bucket == Bucket::Disable {
                for id in ids {
                    off.entry(id.clone()).or_insert_with(|| e.change.title.clone());
                }
            }
        }
        let mut changed = false;
        for e in entries.iter_mut().filter(|e| active(e.bucket)) {
            let Some(m) = &e.meta else { continue };
            let missing = m.depends.keys().filter(|d| !on.contains(*d)).find_map(|d| off.get(d));
            if let Some(title) = missing {
                e.change.reason = Some(format!("necesita {title}"));
                e.bucket = Bucket::Disable;
                changed = true;
            }
        }
        if !changed {
            return;
        }
    }
}

/// `to` es más vieja que `from`. Con el manifest (más nueva primero) manda su orden; si alguna no
/// está, por partes numéricas.
pub fn is_downgrade(from: &str, to: &str, manifest_order: &[String]) -> bool {
    let pos = |v: &str| manifest_order.iter().position(|x| x == v);
    if let (Some(f), Some(t)) = (pos(from), pos(to)) {
        return t > f;
    }
    let parts = |v: &str| v.split(['.', '-']).map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (f, t) = (parts(from), parts(to));
    for i in 0..f.len().max(t.len()) {
        let (a, b) = (f.get(i).copied().unwrap_or(0), t.get(i).copied().unwrap_or(0));
        if a != b {
            return b < a;
        }
    }
    false
}

/// Firma barata de `content.json` (para saber si cambió entre el plan y aplicarlo).
pub fn content_sig(paths: &Paths, profile: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(paths.instance_dir(profile).join("content.json")).unwrap_or_default().hash(&mut h);
    format!("{:016x}", h.finish())
}

async fn candidates(http: &reqwest::Client, it: &Item, target: &Profile) -> Result<Vec<Cand>> {
    if curseforge::is_cf(&it.project_id) {
        let files = curseforge::candidates(curseforge::mod_id(&it.project_id)?, &it.kind, target).await?;
        return Ok(curseforge::by_preference(&files)
            .into_iter()
            .map(|f| Cand { id: f["id"].as_u64().unwrap_or(0).to_string(), label: curseforge::version_label(f) })
            .collect());
    }
    Ok(modrinth::candidate_list(http, &it.project_id, &it.kind, target)
        .await?
        .iter()
        .map(|v: &Value| Cand { id: v["id"].as_str().unwrap_or_default().into(), label: v["version_number"].as_str().unwrap_or_default().into() })
        .collect())
}

fn change(it: &Item) -> Change {
    Change { id: it.project_id.clone(), world: it.world.clone(), title: it.title.clone(), kind: it.kind.clone(), from: it.version_number.clone(), to: None, to_id: None, reason: None }
}

fn jar_meta(paths: &Paths, profile: &str, it: &Item) -> Option<ModMeta> {
    if it.kind != "mod" {
        return None;
    }
    let dir = modrinth::dir_for(paths, profile, "mod", None).ok()?;
    let on = dir.join(&it.file);
    let path = if on.is_file() { on } else { dir.join(format!("{}.disabled", it.file)) };
    fabricmeta::read_any(&path).map(|(m, _)| m)
}

/// En qué lista va un ítem del registro, según cómo está y qué versiones hay.
/// `has_current`: su versión instalada sirve para la nueva. `has_best`: hay alguna que sirva.
fn bucket_for(enabled: bool, off_marked: bool, has_current: bool, has_best: bool, kind: &str) -> Bucket {
    match (has_current, has_best) {
        (true, _) if enabled => Bucket::Keep,
        (true, _) if off_marked => Bucket::Reenable,
        // Apagado a mano y su versión sirve: no se toca ni cuenta como activo.
        (true, _) => Bucket::Skip,
        (false, true) if enabled => Bucket::Update,
        (false, true) if off_marked => Bucket::Reenable,
        (false, true) => Bucket::UpdatedOff,
        (false, false) if !enabled => Bucket::Skip,
        (false, false) if kind == "resourcepack" => Bucket::MaybeBroken,
        (false, false) => Bucket::Disable,
    }
}

/// El proyecto ya no existe en Modrinth o CurseForge (no es un corte de red).
fn project_gone(e: &anyhow::Error) -> bool {
    format!("{e:#}").contains("no encontró ese proyecto")
}

/// Ítems del registro que se revisan: sin shaders y sin data packs de mundos que ya no están.
fn live_items<'a>(paths: &Paths, profile: &str, reg: &'a [Item]) -> Vec<&'a Item> {
    reg.iter()
        .filter(|i| i.kind != "shader")
        .filter(|i| i.world.as_deref().is_none_or(|w| worlds::exists(paths, profile, w)))
        .collect()
}

pub async fn plan(http: &reqwest::Client, paths: &Paths, profile_id: &str, to_mc: &str, manifest: &super::version::Manifest) -> Result<VPlan> {
    let p = profiles::get(paths, profile_id)?;
    if p.pack.is_some() || p.pack_pending {
        bail!("Este perfil es un modpack: la versión la define el pack");
    }
    if p.mc_version == to_mc {
        bail!("El perfil ya está en Minecraft {to_mc}");
    }
    let entry = manifest.versions.iter().find(|v| v.id == to_mc).ok_or_else(|| anyhow::anyhow!("No existe la versión {to_mc}"))?;
    let loader_to = super::loaders::latest(http, &p.loader, to_mc).await?;
    let order: Vec<String> = manifest.versions.iter().map(|v| v.id.clone()).collect();
    let mut target = p.clone();
    target.mc_version = to_mc.into();
    target.loader_version = loader_to.clone();

    // Java que pide la versión nueva.
    let vjson: Value = http.get(&entry.url).send().await?.error_for_status()?.json().await?;
    let java_needed = super::java::required_major(&vjson);
    let java_reset = match (p.java_global, p.java_source.as_str(), p.java_major) {
        (false, src, Some(m)) if src != "path" && m < java_needed => Some(m),
        _ => None,
    };

    // Registro: candidatos en paralelo (8 a la vez).
    let registry = modrinth::list(paths, profile_id);
    let todo: Vec<&Item> = live_items(paths, profile_id, &registry);
    // Todo con dueño adentro de cada futuro, y armados antes (si no, el comando no es `Send`).
    let owned: Vec<Item> = todo.iter().map(|it| Item::clone(it)).collect();
    let mut futs = Vec::new();
    for (i, it) in owned.into_iter().enumerate() {
        let (http, target) = (http.clone(), target.clone());
        futs.push(async move { (i, candidates(&http, &it, &target).await) });
    }
    let found: Vec<(usize, Result<Vec<Cand>>)> = futures_util::stream::iter(futs)
    .buffer_unordered(8)
    .collect()
    .await;
    let mut cands: HashMap<usize, Vec<Cand>> = HashMap::new();
    for (i, r) in found {
        let list = match r {
            Ok(l) => l,
            Err(e) if project_gone(&e) => Vec::new(),
            Err(e) => return Err(anyhow::anyhow!("{}: {e:#}", todo[i].title)),
        };
        cands.insert(i, list);
    }

    let mut entries: Vec<Entry> = Vec::new();
    for (i, it) in todo.iter().enumerate() {
        let list = &cands[&i];
        let mut c = change(it);
        let has_current = list.iter().any(|x| x.id == it.version_id);
        let bucket = bucket_for(it.enabled, it.off_by_version.is_some(), has_current, !list.is_empty(), &it.kind);
        if !has_current {
            if let Some(best) = list.first() {
                c.to = Some(best.label.clone());
                c.to_id = Some(best.id.clone());
            }
        }
        if bucket == Bucket::Disable {
            c.reason = Some(format!("sin versión para {to_mc}"));
        }
        entries.push(Entry { change: c, bucket, meta: jar_meta(paths, profile_id, it) });
    }

    // Sueltos: lo que declara cada jar.
    for it in local::scan(paths, profile_id, &registry) {
        let mut c = change(&it);
        let (bucket, meta) = match it.kind.as_str() {
            "mod" => {
                let meta = jar_meta(paths, profile_id, &it);
                let compat = meta.as_ref().and_then(|m| fabricmeta::mc_compat(m, to_mc));
                let b = match (it.enabled, compat) {
                    (true, Some(true)) => Bucket::Keep,
                    (false, Some(true)) if it.off_by_version.is_some() => Bucket::Reenable,
                    (false, _) => Bucket::Skip,
                    (true, Some(false)) => {
                        c.reason = Some(format!("sin versión para {to_mc}"));
                        Bucket::Disable
                    }
                    (true, None) => {
                        c.reason = Some("no declara versión".into());
                        Bucket::Disable
                    }
                };
                (b, meta)
            }
            "resourcepack" if it.enabled => (Bucket::MaybeBroken, None),
            _ => (Bucket::Skip, None),
        };
        entries.push(Entry { change: c, bucket, meta });
    }

    cascade(&mut entries);

    let pick = |b: Bucket| entries.iter().filter(|e| e.bucket == b).map(|e| e.change.clone()).collect::<Vec<_>>();
    let ws = worlds::list(paths, profile_id).unwrap_or_default();
    let saves = paths.game_dir(profile_id).join("saves");
    Ok(VPlan {
        profile_id: profile_id.into(),
        from_mc: p.mc_version.clone(),
        to_mc: to_mc.into(),
        downgrade: is_downgrade(&p.mc_version, to_mc, &order),
        loader: p.loader.clone(),
        loader_from: p.loader_version.clone(),
        loader_to,
        java_reset,
        java_needed,
        update: pick(Bucket::Update),
        reenable: pick(Bucket::Reenable),
        updated_off: pick(Bucket::UpdatedOff),
        maybe_broken: pick(Bucket::MaybeBroken),
        disable: pick(Bucket::Disable),
        keep: pick(Bucket::Keep),
        worlds: ws.len(),
        worlds_bytes: ws.iter().map(|w| super::storage::dir_size(&saves.join(&w.folder))).sum(),
        content_sig: content_sig(paths, profile_id),
    })
}

// ---------------------------------------------------------------------------
// Aplicar (todo o nada)
// ---------------------------------------------------------------------------

/// Un archivo nuevo ya bajado (en la caché), listo para poner en el perfil.
#[derive(Debug, Clone)]
pub struct StagedItem {
    pub change: Change,
    pub path: PathBuf,
    pub file: String,
    pub label: String,
    pub published: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Staged {
    pub items: Vec<StagedItem>,
    /// Lo que al bajar resultó que no anda (choca con otro, o el autor no deja bajarlo).
    pub disable: Vec<Change>,
}

/// Diario de lo hecho en disco, para deshacerlo (también si Quark se cerró a mitad).
#[derive(Debug, Serialize, Deserialize, Default)]
struct Journal {
    ops: Vec<Op>,
}

#[derive(Debug, Serialize, Deserialize)]
enum Op {
    Moved { from: PathBuf, to: PathBuf },
    Created { path: PathBuf },
}

const SAVED: [&str; 3] = ["content.json", "local-marks.json", "quark.json"];

fn work_dir(paths: &Paths, profile: &str) -> PathBuf {
    paths.instance_dir(profile).join(".vchange")
}

fn write_journal(dir: &Path, j: &Journal) -> Result<()> {
    std::fs::write(dir.join("journal.json"), serde_json::to_vec(j)?)?;
    Ok(())
}

/// Deshace un cambio a medio hacer (si lo hay) y deja el perfil como estaba.
pub fn recover(paths: &Paths, profile: &str) -> Result<()> {
    let dir = work_dir(paths, profile);
    let Ok(bytes) = std::fs::read(dir.join("journal.json")) else {
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        return Ok(());
    };
    let j: Journal = serde_json::from_slice(&bytes).unwrap_or_default();
    for op in j.ops.iter().rev() {
        match op {
            Op::Moved { from, to } => {
                if to.exists() {
                    if let Some(d) = from.parent() {
                        std::fs::create_dir_all(d)?;
                    }
                    std::fs::rename(to, from).with_context(|| format!("No se pudo volver atrás {}", to.display()))?;
                }
            }
            Op::Created { path } => {
                if path.exists() {
                    std::fs::remove_file(path)?;
                }
            }
        }
    }
    let inst = paths.instance_dir(profile);
    for name in SAVED {
        let saved = dir.join("saved").join(name);
        if saved.is_file() {
            std::fs::copy(&saved, inst.join(name))?;
        } else if dir.join("saved").join(format!("{name}.none")).exists() {
            let _ = std::fs::remove_file(inst.join(name));
        }
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Dónde está hoy el archivo de un ítem (activo o `.disabled`).
fn current_path(paths: &Paths, profile: &str, reg: &[Item], c: &Change) -> Option<PathBuf> {
    if local::is_local(&c.id) {
        let (kind, file) = local::parse_id(&c.id).ok()?;
        let dir = modrinth::dir_for(paths, profile, &kind, c.world.as_deref()).ok()?;
        let on = dir.join(&file);
        return Some(if on.exists() { on } else { dir.join(format!("{file}.disabled")) });
    }
    let it = reg.iter().find(|i| i.is(&c.id, c.world.as_deref()))?;
    modrinth::item_path(paths, profile, it)
}

fn off_path(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".disabled");
    PathBuf::from(s)
}

fn on_path(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().strip_suffix(".disabled").unwrap_or(&p.to_string_lossy()).to_string())
}

/// Cambia los archivos y los datos del perfil. Si algo falla, deja todo como estaba.
pub fn commit(paths: &Paths, plan: &VPlan, staged: Staged) -> Result<()> {
    let pid = plan.profile_id.as_str();
    recover(paths, pid)?;
    let dir = work_dir(paths, pid);
    std::fs::create_dir_all(dir.join("saved"))?;
    std::fs::create_dir_all(dir.join("files"))?;
    let inst = paths.instance_dir(pid);
    for name in SAVED {
        if inst.join(name).is_file() {
            std::fs::copy(inst.join(name), dir.join("saved").join(name))?;
        } else {
            std::fs::write(dir.join("saved").join(format!("{name}.none")), b"")?;
        }
    }
    let mut j = Journal::default();
    write_journal(&dir, &j)?;
    match commit_inner(paths, plan, staged, &dir, &mut j) {
        // Borrar el diario es el punto en que el cambio queda hecho: sin diario, `recover` no
        // deshace nada. El resto de la carpeta se borra si se puede.
        Ok(()) => match std::fs::remove_file(dir.join("journal.json")) {
            Ok(()) => {
                let _ = std::fs::remove_dir_all(&dir);
                Ok(())
            }
            Err(e) => {
                let _ = recover(paths, pid);
                Err(anyhow::anyhow!("No se pudo terminar el cambio: {e}"))
            }
        },
        Err(e) => {
            let _ = write_journal(&dir, &j);
            if let Err(r) = recover(paths, pid) {
                return Err(e.context(format!("y no se pudo volver atrás: {r:#}")));
            }
            Err(e)
        }
    }
}

fn commit_inner(paths: &Paths, plan: &VPlan, staged: Staged, dir: &Path, j: &mut Journal) -> Result<()> {
    let pid = plan.profile_id.as_str();
    let mut reg = modrinth::list(paths, pid);
    let mv = |j: &mut Journal, from: PathBuf, to: PathBuf| -> Result<()> {
        j.ops.push(Op::Moved { from: from.clone(), to: to.clone() });
        write_journal(dir, j)?;
        std::fs::rename(&from, &to).with_context(|| format!("No se pudo mover {}", from.display()))
    };
    let staged_ids: HashSet<(String, Option<String>)> = staged.items.iter().map(|s| (s.change.id.clone(), s.change.world.clone())).collect();
    let failed: HashSet<(String, Option<String>)> = staged.disable.iter().map(|c| (c.id.clone(), c.world.clone())).collect();
    let key = |c: &Change| (c.id.clone(), c.world.clone());

    // 1. Archivos nuevos (actualizan, se reactivan con versión nueva, apagados con versión nueva).
    for (n, s) in staged.items.iter().enumerate() {
        let c = &s.change;
        let old = current_path(paths, pid, &reg, c).filter(|p| p.exists());
        let enable = !plan.updated_off.iter().any(|x| key(x) == key(c));
        let ddir = modrinth::dir_for(paths, pid, &c.kind, c.world.as_deref())?;
        std::fs::create_dir_all(&ddir)?;
        if let Some(o) = old {
            mv(j, o.clone(), dir.join("files").join(format!("{n}-{}", o.file_name().unwrap_or_default().to_string_lossy())))?;
        }
        let dest = ddir.join(if enable { s.file.clone() } else { format!("{}.disabled", s.file) });
        // Ya hay un archivo con ese nombre (un suelto del usuario): se guarda al costado antes.
        if dest.exists() {
            mv(j, dest.clone(), dir.join("files").join(format!("{n}-dup-{}", dest.file_name().unwrap_or_default().to_string_lossy())))?;
        }
        j.ops.push(Op::Created { path: dest.clone() });
        write_journal(dir, j)?;
        std::fs::copy(&s.path, &dest).with_context(|| format!("No se pudo copiar {}", s.file))?;
        if let Some(it) = reg.iter_mut().find(|i| i.is(&c.id, c.world.as_deref())) {
            it.version_id = c.to_id.clone().unwrap_or_default();
            it.version_number = s.label.clone();
            it.file = s.file.clone();
            it.published = s.published.clone();
            it.enabled = enable;
            it.off_by_version = None;
            it.updated_off = !enable;
        }
    }

    // 2. Se reactivan sin versión nueva (registro en la misma versión, o sueltos).
    for c in plan.reenable.iter().filter(|c| !staged_ids.contains(&key(c)) && !failed.contains(&key(c))) {
        let Some(p) = current_path(paths, pid, &reg, c) else { continue };
        if p.exists() && p.to_string_lossy().ends_with(".disabled") {
            mv(j, p.clone(), on_path(&p))?;
        }
        if local::is_local(&c.id) {
            local::set_marks(paths, pid, &c.id, c.world.as_deref(), None, false)?;
        } else if let Some(it) = reg.iter_mut().find(|i| i.is(&c.id, c.world.as_deref())) {
            it.enabled = true;
            it.off_by_version = None;
        }
    }

    // 3. Se apagan (lo del plan y lo que falló al bajar si estaba activo).
    for c in plan.disable.iter().chain(staged.disable.iter()) {
        let Some(p) = current_path(paths, pid, &reg, c) else { continue };
        let was_on = p.exists() && !p.to_string_lossy().ends_with(".disabled");
        if !was_on {
            continue;
        }
        if p.is_dir() {
            continue; // los packs en carpeta no se pueden apagar con .disabled
        }
        mv(j, p.clone(), off_path(&p))?;
        if local::is_local(&c.id) {
            local::set_marks(paths, pid, &c.id, c.world.as_deref(), Some(plan.from_mc.clone()), false)?;
        } else if let Some(it) = reg.iter_mut().find(|i| i.is(&c.id, c.world.as_deref())) {
            it.enabled = false;
            it.off_by_version = Some(plan.from_mc.clone());
        }
    }

    modrinth::save(paths, pid, &reg)?;
    let mut p = profiles::get(paths, pid)?;
    p.mc_version = plan.to_mc.clone();
    p.loader_version = plan.loader_to.clone();
    p.installed = false;
    if plan.java_reset.is_some() {
        p.java_major = None;
    }
    profiles::save(paths, &p)?;
    Ok(())
}

/// Baja lo nuevo a la caché (no toca el perfil) y revisa choques entre los mods que quedan.
pub async fn fetch_all(http: &reqwest::Client, paths: &Paths, plan: &VPlan, on: &(dyn Fn(u64, u64) + Sync)) -> Result<Staged> {
    let todo: Vec<Change> = plan.update.iter().chain(plan.reenable.iter()).chain(plan.updated_off.iter()).filter(|c| c.to_id.is_some() && !local::is_local(&c.id)).cloned().collect();
    let total = todo.len() as u64;
    let mut staged = Staged::default();
    on(0, total);
    for (i, c) in todo.into_iter().enumerate() {
        let vid = c.to_id.clone().unwrap_or_default();
        let got = if curseforge::is_cf(&c.id) {
            curseforge::fetch_file(paths, &c.id, &vid).await.map_err(|e| anyhow::anyhow!("{}: {e:#}", c.title))?
        } else {
            Some(modrinth::fetch_version(http, paths, &vid).await.map_err(|e| anyhow::anyhow!("{}: {e:#}", c.title))?)
        };
        match got {
            Some((path, file, label, published)) => staged.items.push(StagedItem { change: c, path, file, label, published }),
            None => staged.disable.push(Change { reason: Some("el autor no deja bajarlo desde launchers".into()), ..c }),
        }
        on(i as u64 + 1, total);
    }

    // Choques: cada mod nuevo contra el resto de lo que queda activo (y el cargador nuevo).
    let reg = modrinth::list(paths, &plan.profile_id);
    let mut metas: Vec<(Option<(String, Option<String>)>, ModMeta)> = Vec::new();
    if let Some(m) = plan.loader_to.as_deref().and_then(|v| fabricmeta::loader_meta_for(&plan.loader, v)) {
        metas.push((None, m));
    }
    let staged_keys: HashSet<(String, Option<String>)> = staged.items.iter().map(|s| (s.change.id.clone(), s.change.world.clone())).collect();
    for c in plan.keep.iter().chain(plan.reenable.iter()).filter(|c| c.kind == "mod" && !staged_keys.contains(&(c.id.clone(), c.world.clone()))) {
        if let Some(m) = current_path(paths, &plan.profile_id, &reg, c).and_then(|p| fabricmeta::read_any(&p)).map(|(m, _)| m) {
            metas.push((Some((c.id.clone(), c.world.clone())), m));
        }
    }
    let enabled_staged = |s: &StagedItem| !plan.updated_off.iter().any(|x| x.id == s.change.id && x.world == s.change.world);
    for s in staged.items.iter().filter(|s| s.change.kind == "mod" && enabled_staged(s)) {
        if let Some((m, _)) = fabricmeta::read_any(&s.path) {
            metas.push((Some((s.change.id.clone(), s.change.world.clone())), m));
        }
    }
    let mut clash: Vec<(usize, String)> = Vec::new();
    for (i, s) in staged.items.iter().enumerate().filter(|(_, s)| s.change.kind == "mod" && enabled_staged(s)) {
        let me = (s.change.id.clone(), s.change.world.clone());
        let Some((m, _)) = fabricmeta::read_any(&s.path) else { continue };
        let others: Vec<ModMeta> = metas.iter().filter(|(k, _)| k.as_ref() != Some(&me)).map(|(_, m)| m.clone()).collect();
        if let Some(r) = fabricmeta::conflict(&m, &others) {
            clash.push((i, r));
        }
    }
    for (i, r) in clash.into_iter().rev() {
        let s = staged.items.remove(i);
        staged.disable.push(Change { reason: Some(r), ..s.change });
    }
    Ok(staged)
}

/// Todo el cambio: revisa que el plan siga valiendo, copia los mundos, baja y cambia.
/// `emit(etapa, hechos, total)`: "backup" · "download" · "commit".
pub async fn apply(http: &reqwest::Client, paths: &Paths, plan: &VPlan, emit: &(dyn Fn(&'static str, u64, u64) + Sync)) -> Result<()> {
    let pid = plan.profile_id.as_str();
    recover(paths, pid)?;
    let p = profiles::get(paths, pid)?;
    if p.mc_version != plan.from_mc || content_sig(paths, pid) != plan.content_sig {
        bail!("El perfil cambió, volvé a revisar");
    }
    // Primero se baja todo (no toca el perfil): si falla la red, no quedan copias de mundos de más.
    let staged = fetch_all(http, paths, plan, &|d, t| emit("download", d, t)).await?;
    let note = format!("antes de pasar a {}", plan.to_mc);
    let ws = worlds::list(paths, pid)?;
    for (i, w) in ws.iter().enumerate() {
        emit("backup", i as u64, ws.len() as u64);
        let (paths2, pid2, folder, note2) = (paths.clone(), pid.to_string(), w.folder.clone(), note.clone());
        tokio::task::spawn_blocking(move || super::backups::create(&paths2, &pid2, &folder, "auto", Some(&note2), &|_, _| {})).await??;
    }
    emit("backup", ws.len() as u64, ws.len() as u64);
    emit("commit", 0, 1);
    let (paths2, plan2) = (paths.clone(), plan.clone());
    tokio::task::spawn_blocking(move || commit(&paths2, &plan2, staged)).await??;
    let _ = std::fs::remove_file(paths.instance_dir(pid).join("updates.json"));
    let _ = modrinth::enrich(http, paths, pid).await;
    emit("commit", 1, 1);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mod_entry(id: &str, bucket: Bucket, provides: &[&str], depends: &[&str]) -> Entry {
        Entry {
            change: Change { id: id.into(), world: None, title: id.to_uppercase(), kind: "mod".into(), from: "1".into(), to: None, to_id: None, reason: None },
            bucket,
            meta: Some(ModMeta {
                id: id.into(),
                provides: provides.iter().map(|s| s.to_string()).collect(),
                depends: depends.iter().map(|d| (d.to_string(), vec!["*".to_string()])).collect(),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn cascade_apaga_dependientes() {
        let mut e = vec![
            mod_entry("a", Bucket::Keep, &[], &["b", "fabricloader", "minecraft"]),
            mod_entry("b", Bucket::Disable, &[], &[]),
            mod_entry("c", Bucket::Update, &[], &["fabric-api"]),
            mod_entry("d", Bucket::Keep, &[], &["a"]),
        ];
        cascade(&mut e);
        assert_eq!(e[0].bucket, Bucket::Disable);
        assert_eq!(e[0].change.reason.as_deref(), Some("necesita B"));
        assert_eq!(e[2].bucket, Bucket::Update, "depende de algo que no está en el perfil: no se toca");
        assert_eq!(e[3].bucket, Bucket::Disable, "en cadena");
        assert_eq!(e[3].change.reason.as_deref(), Some("necesita A"));
    }

    #[test]
    fn cascade_respeta_proveedor_alternativo() {
        let mut e = vec![
            mod_entry("a", Bucket::Keep, &[], &["b"]),
            mod_entry("b", Bucket::Disable, &[], &[]),
            mod_entry("d", Bucket::Keep, &["b"], &[]),
        ];
        cascade(&mut e);
        assert_eq!(e[0].bucket, Bucket::Keep);
    }

    #[test]
    fn es_bajada() {
        let order: Vec<String> = ["1.21.10", "1.21.4", "1.21.1", "1.21", "1.20.1"].iter().map(|s| s.to_string()).collect();
        assert!(is_downgrade("1.21.10", "1.21.1", &order));
        assert!(!is_downgrade("1.20.1", "1.21", &order));
        assert!(is_downgrade("1.21.10", "1.21.1", &[]));
        assert!(!is_downgrade("1.20.1", "1.21", &[]));
        assert!(!is_downgrade("1.21", "1.21.1", &[]));
        assert!(is_downgrade("26.3", "1.21.10", &[]));
    }

    // --- commit -------------------------------------------------------------

    fn ch(id: &str, from: &str, to: Option<&str>) -> Change {
        Change { id: id.into(), world: None, title: id.into(), kind: "mod".into(), from: from.into(), to: to.map(Into::into), to_id: to.map(|t| format!("v-{t}")), reason: None }
    }

    /// Perfil con: a (activo, se actualiza), b (activo, se apaga), c (apagado por versión, se
    /// reactiva con versión nueva), y un suelto que se apaga.
    fn armar(tag: &str) -> (Paths, String, VPlan, Staged, PathBuf) {
        let root = std::env::temp_dir().join(format!("quark-vc-{tag}-{}", profiles::now_ms()));
        let paths = Paths::new(root.clone());
        let p = profiles::create(&paths, "V", "1.21.1", "fabric", Some("0.16.9".into())).unwrap();
        let mods = paths.game_dir(&p.id).join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        for (f, body) in [("a-1.jar", "A1"), ("b-1.jar", "B1"), ("c-1.jar.disabled", "C1"), ("suelto.jar", "S")] {
            std::fs::write(mods.join(f), body).unwrap();
        }
        let item = |id: &str, file: &str, enabled: bool, off: Option<&str>| Item {
            project_id: id.into(), version_id: "v-1".into(), title: id.into(), version_number: "1".into(), kind: "mod".into(), file: file.into(),
            icon_url: None, enabled, dependency: false, author: None, published: None, world: None, off_by_version: off.map(Into::into), updated_off: false,
        };
        modrinth::save(&paths, &p.id, &[item("a", "a-1.jar", true, None), item("b", "b-1.jar", true, None), item("c", "c-1.jar", false, Some("1.20.1"))]).unwrap();
        let cache = root.join("cache-test");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("a-2.jar"), "A2").unwrap();
        std::fs::write(cache.join("c-2.jar"), "C2").unwrap();
        let plan = VPlan {
            profile_id: p.id.clone(), from_mc: "1.21.1".into(), to_mc: "1.21.10".into(), downgrade: false, loader: "fabric".into(),
            loader_from: Some("0.16.9".into()), loader_to: Some("0.17.2".into()), java_reset: None, java_needed: 21,
            update: vec![ch("a", "1", Some("2"))], reenable: vec![ch("c", "1", Some("2"))], updated_off: vec![], maybe_broken: vec![],
            disable: vec![ch("b", "1", None), ch("local:mod:suelto.jar", "", None)], keep: vec![], worlds: 0, worlds_bytes: 0,
            content_sig: content_sig(&paths, &p.id),
        };
        let st = |c: Change, f: &str| StagedItem { change: c, path: cache.join(f), file: f.into(), label: "2".into(), published: Some("2026-12-01".into()) };
        let staged = Staged { items: vec![st(ch("a", "1", Some("2")), "a-2.jar"), st(ch("c", "1", Some("2")), "c-2.jar")], disable: vec![] };
        (paths, p.id, plan, staged, mods)
    }

    fn foto(paths: &Paths, id: &str, mods: &Path) -> Vec<(String, Vec<u8>)> {
        let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(mods).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
        for n in ["content.json", "quark.json"] {
            v.push((n.into(), std::fs::read(paths.instance_dir(id).join(n)).unwrap_or_default()));
        }
        v.sort();
        v
    }

    #[test]
    fn commit_reemplaza_y_marca() {
        let (paths, id, plan, staged, mods) = armar("ok");
        commit(&paths, &plan, staged).unwrap();
        let mut files: Vec<String> = std::fs::read_dir(&mods).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        files.sort();
        assert_eq!(files, ["a-2.jar", "b-1.jar.disabled", "c-2.jar", "suelto.jar.disabled"]);
        let reg = modrinth::list(&paths, &id);
        let get = |id: &str| reg.iter().find(|i| i.project_id == id).unwrap().clone();
        assert_eq!((get("a").file.as_str(), get("a").version_id.as_str(), get("a").enabled), ("a-2.jar", "v-2", true));
        assert_eq!((get("b").enabled, get("b").off_by_version.as_deref()), (false, Some("1.21.1")));
        assert_eq!((get("c").enabled, get("c").off_by_version.as_deref(), get("c").file.as_str()), (true, None, "c-2.jar"));
        let s = local::scan(&paths, &id, &reg);
        assert_eq!(s[0].off_by_version.as_deref(), Some("1.21.1"));
        let p = profiles::get(&paths, &id).unwrap();
        assert_eq!((p.mc_version.as_str(), p.loader_version.as_deref(), p.installed), ("1.21.10", Some("0.17.2"), false));
        assert!(!work_dir(&paths, &id).exists());
    }

    #[test]
    fn commit_falla_y_vuelve_atras() {
        let (paths, id, plan, mut staged, mods) = armar("falla");
        let antes = foto(&paths, &id, &mods);
        // El segundo archivo nuevo no existe: falla a mitad, después de haber tocado "a".
        staged.items[1].path = PathBuf::from("Z:/no/existe.jar");
        assert!(commit(&paths, &plan, staged).is_err());
        assert_eq!(foto(&paths, &id, &mods), antes);
        assert!(!work_dir(&paths, &id).exists());
    }

    #[test]
    fn commit_retoma_intento_cortado() {
        let (paths, id, plan, staged, mods) = armar("cortado");
        let antes = foto(&paths, &id, &mods);
        // Simula Quark cerrado a mitad: "a" movido al costado y el diario escrito.
        let dir = work_dir(&paths, &id);
        std::fs::create_dir_all(dir.join("saved")).unwrap();
        std::fs::create_dir_all(dir.join("files")).unwrap();
        for n in SAVED {
            let f = paths.instance_dir(&id).join(n);
            if f.is_file() { std::fs::copy(&f, dir.join("saved").join(n)).unwrap(); } else { std::fs::write(dir.join("saved").join(format!("{n}.none")), b"").unwrap(); }
        }
        let to = dir.join("files").join("0-a-1.jar");
        std::fs::rename(mods.join("a-1.jar"), &to).unwrap();
        write_journal(&dir, &Journal { ops: vec![Op::Moved { from: mods.join("a-1.jar"), to }] }).unwrap();
        recover(&paths, &id).unwrap();
        assert_eq!(foto(&paths, &id, &mods), antes);
        // Y después el cambio anda normal.
        commit(&paths, &plan, staged).unwrap();
        assert_eq!(profiles::get(&paths, &id).unwrap().mc_version, "1.21.10");
    }

    // --- arreglos de la revisión ---------------------------------------------

    #[test]
    fn bucket_apagado_a_mano_compatible_no_cuenta_como_activo() {
        // Apagado por el usuario (sin marca), su versión actual sirve: no se lista y no es activo.
        assert_eq!(bucket_for(false, false, true, true, "mod"), Bucket::Skip);
        assert_eq!(bucket_for(false, true, true, true, "mod"), Bucket::Reenable);
        assert_eq!(bucket_for(true, false, true, true, "mod"), Bucket::Keep);
        assert_eq!(bucket_for(true, false, false, true, "mod"), Bucket::Update);
        assert_eq!(bucket_for(false, false, false, true, "mod"), Bucket::UpdatedOff);
        assert_eq!(bucket_for(true, false, false, false, "resourcepack"), Bucket::MaybeBroken);
        assert_eq!(bucket_for(true, false, false, false, "mod"), Bucket::Disable);
        assert_eq!(bucket_for(false, false, false, false, "mod"), Bucket::Skip);
    }

    #[test]
    fn proyecto_borrado_no_corta_el_plan() {
        assert!(project_gone(&anyhow::anyhow!("Modrinth no encontró ese proyecto")));
        assert!(project_gone(&anyhow::anyhow!("CurseForge no encontró ese proyecto")));
        assert!(!project_gone(&anyhow::anyhow!("No hay conexión con Modrinth")));
    }

    #[test]
    fn data_pack_de_mundo_borrado_no_entra() {
        let (paths, id, _, _, _) = armar("dpborrado");
        let saves = paths.game_dir(&id).join("saves");
        std::fs::create_dir_all(saves.join("Vive").join("datapacks")).unwrap();
        std::fs::write(saves.join("Vive").join("level.dat"), b"x").unwrap();
        let mk = |pid: &str, w: Option<&str>| Item { world: w.map(Into::into), kind: "datapack".into(), project_id: pid.into(), ..modrinth::list(&paths, &id)[0].clone() };
        let reg = vec![mk("dp1", Some("Vive")), mk("dp2", Some("Borrado")), mk("m", None)];
        let live: Vec<&str> = live_items(&paths, &id, &reg).iter().map(|i| i.project_id.as_str()).collect();
        assert_eq!(live, ["dp1", "m"]);
    }

    #[test]
    fn commit_no_pisa_un_suelto_con_el_mismo_nombre() {
        let (paths, id, plan, mut staged, mods) = armar("mismonombre");
        // El usuario ya tiene un jar suelto con el nombre del archivo nuevo de "a".
        std::fs::write(mods.join("a-2.jar"), "DEL USUARIO").unwrap();
        let antes = foto(&paths, &id, &mods);
        staged.items[1].path = PathBuf::from("Z:/no/existe.jar"); // falla después de tocar "a"
        assert!(commit(&paths, &plan, staged).is_err());
        assert_eq!(foto(&paths, &id, &mods), antes, "el suelto vuelve a estar");
    }

    #[test]
    fn recover_sin_diario_no_deshace() {
        // Un cambio terminado deja .vchange sin diario (si no se pudo borrar): no se deshace nada.
        let (paths, id, plan, staged, mods) = armar("sindiario");
        commit(&paths, &plan, staged).unwrap();
        let despues = foto(&paths, &id, &mods);
        let dir = work_dir(&paths, &id);
        std::fs::create_dir_all(dir.join("saved")).unwrap();
        std::fs::write(dir.join("saved").join("quark.json"), b"{}").unwrap();
        recover(&paths, &id).unwrap();
        assert_eq!(foto(&paths, &id, &mods), despues);
        assert!(!dir.exists());
    }
}
