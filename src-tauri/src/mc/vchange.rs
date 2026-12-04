//! Cambiar la versión de Minecraft de un perfil común (no de modpack).
//!
//! `plan` revisa todo sin tocar nada: versión del cargador, qué contenido tiene versión para la
//! nueva versión de Minecraft, qué se apaga (y por qué), Java y mundos a copiar. `apply` (abajo)
//! copia los mundos, baja lo nuevo y cambia los archivos con vuelta atrás si algo falla.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, bail};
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
    pub content_sig: u64,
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
pub fn content_sig(paths: &Paths, profile: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(paths.instance_dir(profile).join("content.json")).unwrap_or_default().hash(&mut h);
    h.finish()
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
    let todo: Vec<&Item> = registry.iter().filter(|i| i.kind != "shader").collect();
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
        cands.insert(i, r.map_err(|e| anyhow::anyhow!("{}: {e:#}", todo[i].title))?);
    }

    let mut entries: Vec<Entry> = Vec::new();
    for (i, it) in todo.iter().enumerate() {
        let list = &cands[&i];
        let mut c = change(it);
        let bucket = match list.first() {
            Some(_) if list.iter().any(|x| x.id == it.version_id) => {
                if it.enabled || it.off_by_version.is_none() { Bucket::Keep } else { Bucket::Reenable }
            }
            Some(best) => {
                c.to = Some(best.label.clone());
                c.to_id = Some(best.id.clone());
                match (it.enabled, it.off_by_version.is_some()) {
                    (true, _) => Bucket::Update,
                    (false, true) => Bucket::Reenable,
                    (false, false) => Bucket::UpdatedOff,
                }
            }
            None if !it.enabled => Bucket::Skip,
            None if it.kind == "resourcepack" => Bucket::MaybeBroken,
            None => {
                c.reason = Some(format!("sin versión para {to_mc}"));
                Bucket::Disable
            }
        };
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
}
