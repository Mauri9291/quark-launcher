//! Metadatos de mods dentro del jar y comparación de versiones con la sintaxis de Fabric: `*`,
//! `1.2.x`, `>=1.2`, `<1.3`, `~1.2`, `^1.2`, `=1.2`, rangos separados por espacio (todas deben
//! cumplirse) y listas (alcanza con una).
//!
//! Se leen los cuatro formatos: `fabric.mod.json`, `quilt.mod.json`, `META-INF/neoforge.mods.toml`
//! o `META-INF/mods.toml` (Forge y NeoForge; sus rangos Maven `[1.2,1.3)` se pasan a la sintaxis de
//! Fabric) y `mcmod.info` (Forge viejo, sin dependencias).
//!
//! Sirve para saber, antes de instalar, si una versión choca con los mods del perfil:
//! Modrinth no publica esto (Sodium 0.9.3 "rompe" a Iris ≤ 1.12.0 solo en su jar).

use std::cmp::Ordering;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use serde_json::Value;

#[derive(Debug, Clone, Default)]
pub struct ModMeta {
    pub id: String,
    pub version: String,
    /// Otros ids que este mod también "es" (`provides`).
    pub provides: Vec<String>,
    /// id → alternativas (cada una es un predicado con condiciones separadas por espacio).
    pub depends: HashMap<String, Vec<String>>,
    pub breaks: HashMap<String, Vec<String>>,
    pub name: String,
}

impl ModMeta {
    fn is(&self, id: &str) -> bool {
        self.id == id || self.provides.iter().any(|p| p == id)
    }
}

fn preds(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
        _ => vec!["*".into()],
    }
}

fn map_of(v: &Value) -> HashMap<String, Vec<String>> {
    v.as_object().map(|o| o.iter().map(|(k, v)| (k.clone(), preds(v))).collect()).unwrap_or_default()
}

pub fn parse_json(bytes: &[u8]) -> Option<ModMeta> {
    // Algunos mods traen saltos de línea o tabs crudos dentro de strings: se toleran.
    let text = String::from_utf8_lossy(bytes).replace(['\n', '\r', '\t'], " ");
    let v: Value = serde_json::from_str(&text).ok()?;
    Some(ModMeta {
        id: v["id"].as_str()?.to_string(),
        version: v["version"].as_str().unwrap_or("0").to_string(),
        provides: v["provides"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
        depends: map_of(&v["depends"]),
        breaks: map_of(&v["breaks"]),
        name: v["name"].as_str().unwrap_or_default().to_string(),
    })
}

/// Metadatos para la revisión de choques, de cualquier cargador.
pub fn read_jar(path: &Path) -> Option<ModMeta> {
    read_any(path).map(|(m, _)| m)
}

/// Lo que se muestra de un archivo suelto: nombre, versión, autores, descripción e ícono.
#[derive(Debug, Clone, Default)]
pub struct Display {
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    pub description: String,
    pub icon: Option<Vec<u8>>,
}

type Jar = zip::ZipArchive<std::fs::File>;

fn entry(zip: &mut Jar, name: &str, max: u64) -> Option<Vec<u8>> {
    let e = zip.by_name(name).ok()?;
    if e.size() > max {
        return None;
    }
    let mut buf = Vec::new();
    e.take(max).read_to_end(&mut buf).ok()?;
    Some(buf)
}

const MAX_META: u64 = 2 * 1024 * 1024;
const MAX_ICON: u64 = 512 * 1024;

fn icon(zip: &mut Jar, path: &str) -> Option<Vec<u8>> {
    let p = path.trim_start_matches('/');
    (!p.is_empty() && !p.contains("..")).then(|| entry(zip, p, MAX_ICON)).flatten()
}

fn names(v: &Value) -> Vec<String> {
    match v {
        Value::String(s) => s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(String::from).or_else(|| x["name"].as_str().map(String::from))).collect(),
        Value::Object(o) => o.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// Metadatos y lo que se muestra, del formato que traiga el jar.
pub fn read_any(path: &Path) -> Option<(ModMeta, Display)> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    if let Some(b) = entry(&mut zip, "fabric.mod.json", MAX_META) {
        let meta = parse_json(&b)?;
        let text = String::from_utf8_lossy(&b).replace(['\n', '\r', '\t'], " ");
        let v: Value = serde_json::from_str(&text).unwrap_or_default();
        // "icon": "a.png" o { "64": "a64.png", "128": "a128.png" } (el más grande)
        let ic = match &v["icon"] {
            Value::String(s) => Some(s.clone()),
            Value::Object(o) => o.iter().max_by_key(|(k, _)| k.parse::<u32>().unwrap_or(0)).and_then(|(_, v)| v.as_str().map(String::from)),
            _ => None,
        };
        let d = Display { name: meta.name.clone(), version: meta.version.clone(), authors: names(&v["authors"]), description: v["description"].as_str().unwrap_or_default().into(), icon: ic.and_then(|i| icon(&mut zip, &i)) };
        return Some((meta, d));
    }
    if let Some(b) = entry(&mut zip, "quilt.mod.json", MAX_META) {
        let v: Value = serde_json::from_slice(&b).ok()?;
        let (meta, d) = parse_quilt(&v)?;
        let ic = v["quilt_loader"]["metadata"]["icon"].as_str().map(String::from);
        return Some((meta, Display { icon: ic.and_then(|i| icon(&mut zip, &i)), ..d }));
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(b) = entry(&mut zip, name, MAX_META) {
            let manifest = entry(&mut zip, "META-INF/MANIFEST.MF", MAX_META).map(|m| String::from_utf8_lossy(&m).into_owned()).unwrap_or_default();
            let jar_version = manifest.lines().find_map(|l| l.strip_prefix("Implementation-Version:")).map(|v| v.trim().to_string());
            let (meta, d, logo) = parse_toml(&String::from_utf8_lossy(&b), jar_version.as_deref())?;
            return Some((meta, Display { icon: logo.and_then(|l| icon(&mut zip, &l)), ..d }));
        }
    }
    if let Some(b) = entry(&mut zip, "mcmod.info", MAX_META) {
        let text = String::from_utf8_lossy(&b).replace(['\n', '\r', '\t'], " ");
        let v: Value = serde_json::from_str(&text).ok()?;
        let m = v.as_array().and_then(|a| a.first()).or_else(|| v["modList"].as_array().and_then(|a| a.first()))?;
        let meta = ModMeta { id: m["modid"].as_str()?.to_string(), version: m["version"].as_str().unwrap_or("0").into(), name: m["name"].as_str().unwrap_or_default().into(), ..Default::default() };
        let logo = m["logoFile"].as_str().map(String::from);
        let d = Display { name: meta.name.clone(), version: meta.version.clone(), authors: names(&m["authorList"]), description: m["description"].as_str().unwrap_or_default().into(), icon: logo.and_then(|l| icon(&mut zip, &l)) };
        return Some((meta, d));
    }
    None
}

/// `quilt.mod.json`: dependencias como "id" o { id, versions: "…" | ["…"] }.
fn parse_quilt(v: &Value) -> Option<(ModMeta, Display)> {
    let q = &v["quilt_loader"];
    let deps = |x: &Value| -> HashMap<String, Vec<String>> {
        x.as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| match d {
                Value::String(id) => Some((id.clone(), vec!["*".to_string()])),
                Value::Object(_) => Some((d["id"].as_str()?.to_string(), match &d["versions"] {
                    Value::Null => vec!["*".into()],
                    other => preds(other),
                })),
                _ => None,
            })
            .collect()
    };
    let meta = ModMeta {
        id: q["id"].as_str()?.to_string(),
        version: q["version"].as_str().unwrap_or("0").into(),
        provides: q["provides"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(String::from).or_else(|| p["id"].as_str().map(String::from))).collect(),
        depends: deps(&q["depends"]),
        breaks: deps(&q["breaks"]),
        name: q["metadata"]["name"].as_str().unwrap_or_default().into(),
    };
    let d = Display { name: meta.name.clone(), version: meta.version.clone(), authors: names(&q["metadata"]["contributors"]), description: q["metadata"]["description"].as_str().unwrap_or_default().into(), icon: None };
    Some((meta, d))
}

/// Rango Maven (`[1.2,1.3)`, `[47,)`, `(,2]`, `[1.0]`, varios separados por coma) → predicados
/// de Fabric (cada rango es una alternativa).
pub fn maven_to_preds(range: &str) -> Vec<String> {
    let r = range.trim();
    if r.is_empty() || r == "*" {
        return vec!["*".into()];
    }
    // Sin corchetes es una versión "recomendada": Forge acepta cualquiera.
    if !r.starts_with(['[', '(']) {
        return vec!["*".into()];
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in r.chars() {
        cur.push(c);
        if c == ']' || c == ')' {
            out.push(std::mem::take(&mut cur));
        }
    }
    out.iter()
        .filter_map(|part| {
            let p = part.trim().trim_start_matches(',').trim();
            let (open, close) = (p.chars().next()?, p.chars().last()?);
            let inner = &p[1..p.len() - 1];
            match inner.split_once(',') {
                None => Some(format!("={}", inner.trim())),
                Some((lo, hi)) => {
                    let mut conds = Vec::new();
                    if !lo.trim().is_empty() {
                        conds.push(format!("{}{}", if open == '[' { ">=" } else { ">" }, lo.trim()));
                    }
                    if !hi.trim().is_empty() {
                        conds.push(format!("{}{}", if close == ']' { "<=" } else { "<" }, hi.trim()));
                    }
                    Some(if conds.is_empty() { "*".into() } else { conds.join(" ") })
                }
            }
        })
        .collect()
}

/// `mods.toml` / `neoforge.mods.toml`: el primer `[[mods]]` y sus `[[dependencies.<id>]]`.
/// `incompatible` (NeoForge) es un choque; obligatorias y opcionales con rango se revisan igual
/// (la revisión solo mira las que están instaladas).
fn parse_toml(text: &str, jar_version: Option<&str>) -> Option<(ModMeta, Display, Option<String>)> {
    let v: toml::Value = toml::from_str(text).ok()?;
    let m = v.get("mods")?.as_array()?.first()?;
    let s = |t: &toml::Value, k: &str| t.get(k).and_then(|x| x.as_str()).map(String::from);
    let id = s(m, "modId")?;
    let mut version = s(m, "version").unwrap_or_else(|| "0".into());
    if version.contains("${") {
        version = jar_version.unwrap_or("0").to_string();
    }
    let mut depends = HashMap::new();
    let mut breaks = HashMap::new();
    if let Some(list) = v.get("dependencies").and_then(|d| d.get(&id)).and_then(|d| d.as_array()) {
        for d in list {
            let Some(dep) = s(d, "modId") else { continue };
            let range = s(d, "versionRange").unwrap_or_default();
            let kind = s(d, "type").map(|t| t.to_lowercase());
            if kind.as_deref() == Some("incompatible") {
                breaks.insert(dep, maven_to_preds(&range));
            } else if kind.as_deref() != Some("discouraged") {
                depends.insert(dep, maven_to_preds(&range));
            }
        }
    }
    let name = s(m, "displayName").unwrap_or_default();
    let logo = s(m, "logoFile").or_else(|| s(&v, "logoFile"));
    let authors = s(m, "authors").or_else(|| s(&v, "authors")).map(|a| a.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    let desc = s(m, "description").unwrap_or_default().trim().to_string();
    let meta = ModMeta { id, version: version.clone(), provides: Vec::new(), depends, breaks, name: name.clone() };
    Some((meta, Display { name, version, authors, description: desc, icon: None }, logo))
}

// ---------------------------------------------------------------------------
// Versiones
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct Ver {
    nums: Vec<u64>,
    pre: Option<String>,
}

fn parse_ver(s: &str) -> Option<Ver> {
    let s = s.trim();
    let s = s.split('+').next()?; // sin metadatos de build
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (s, None),
    };
    let nums: Option<Vec<u64>> = core.split('.').map(|p| p.parse().ok()).collect();
    let nums = nums?;
    if nums.is_empty() {
        return None;
    }
    Some(Ver { nums, pre })
}

fn cmp_ver(a: &Ver, b: &Ver) -> Ordering {
    let n = a.nums.len().max(b.nums.len());
    for i in 0..n {
        let (x, y) = (a.nums.get(i).copied().unwrap_or(0), b.nums.get(i).copied().unwrap_or(0));
        match x.cmp(&y) {
            Ordering::Equal => {}
            o => return o,
        }
    }
    match (&a.pre, &b.pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater, // 1.0 > 1.0-beta
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => cmp_pre(x, y),
    }
}

fn cmp_pre(a: &str, b: &str) -> Ordering {
    for (x, y) in a.split('.').zip(b.split('.')) {
        let o = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(i), Ok(j)) => i.cmp(&j),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            _ => x.cmp(y),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

/// Una condición suelta: `>=1.2`, `1.2.x`, `~1.2`, `*`…
fn matches_one(version: &str, cond: &str) -> bool {
    let cond = cond.trim();
    if cond.is_empty() || cond == "*" {
        return true;
    }
    let (op, rest) = ["<=", ">=", "<", ">", "=", "~", "^"]
        .iter()
        .find_map(|op| cond.strip_prefix(op).map(|r| (*op, r.trim())))
        .unwrap_or(("", cond));

    // Comodín: 1.2.x / 1.2.*
    if op.is_empty() && (rest.ends_with(".x") || rest.ends_with(".X") || rest.ends_with(".*")) {
        let prefix: Vec<&str> = rest.trim_end_matches(['x', 'X', '*']).trim_end_matches('.').split('.').collect();
        let Some(v) = parse_ver(version) else { return version.starts_with(rest.trim_end_matches(['x', 'X', '*'])) };
        return prefix.iter().enumerate().all(|(i, p)| p.parse::<u64>().ok() == Some(v.nums.get(i).copied().unwrap_or(0)));
    }

    let (Some(v), Some(t)) = (parse_ver(version), parse_ver(rest)) else {
        // Versiones que no son semver: solo igualdad exacta.
        return (op.is_empty() || op == "=") && version == rest;
    };
    let c = cmp_ver(&v, &t);
    match op {
        ">=" => c != Ordering::Less,
        "<=" => c != Ordering::Greater,
        ">" => c == Ordering::Greater,
        "<" => c == Ordering::Less,
        "~" => c != Ordering::Less && v.nums.first() == t.nums.first() && v.nums.get(1).copied().unwrap_or(0) == t.nums.get(1).copied().unwrap_or(0),
        "^" => c != Ordering::Less && v.nums.first() == t.nums.first(),
        _ => c == Ordering::Equal,
    }
}

/// Un predicado completo: condiciones separadas por espacio (todas).
fn matches_pred(version: &str, pred: &str) -> bool {
    pred.split_whitespace().all(|c| matches_one(version, c)) || pred.trim().is_empty()
}

/// Alguna de las alternativas.
pub fn matches_any(version: &str, preds: &[String]) -> bool {
    preds.iter().any(|p| matches_pred(version, p))
}

/// Si el jar declara que anda con esa versión de Minecraft. `None`: no declara nada.
pub fn mc_compat(meta: &ModMeta, mc: &str) -> Option<bool> {
    let preds = meta.depends.get("minecraft").filter(|p| !p.is_empty())?;
    Some(matches_any(mc, preds))
}

/// Ids que no son mods del perfil. Fabric Loader sí se revisa si viene en la lista de instalados
/// (`loader_meta`): un mod puede pedir un loader más nuevo que el del perfil.
fn is_platform(id: &str) -> bool {
    matches!(id, "minecraft" | "java" | "javafml" | "lowcodefml")
}

/// Fabric Loader del perfil como si fuera un mod más, para revisar lo que piden los mods.
pub fn loader_meta(version: &str) -> ModMeta {
    ModMeta { id: "fabricloader".into(), version: version.into(), name: "Fabric Loader".into(), ..Default::default() }
}

/// El cargador del perfil como un mod más (los mods piden `fabricloader`, `quilt_loader`,
/// `forge` o `neoforge` con un rango de versiones).
pub fn loader_meta_for(loader: &str, version: &str) -> Option<ModMeta> {
    let (id, name) = match loader {
        "fabric" => ("fabricloader", "Fabric Loader"),
        "quilt" => ("quilt_loader", "Quilt Loader"),
        "forge" => ("forge", "Forge"),
        "neoforge" => ("neoforge", "NeoForge"),
        _ => return None,
    };
    Some(ModMeta { id: id.into(), version: version.into(), name: name.into(), ..Default::default() })
}

fn label(m: &ModMeta) -> String {
    let n = if m.name.is_empty() { &m.id } else { &m.name };
    format!("{n} {}", m.version)
}

/// ¿Choca `cand` con los mods instalados? Devuelve el motivo en castellano.
pub fn conflict(cand: &ModMeta, installed: &[ModMeta]) -> Option<String> {
    for o in installed.iter().filter(|o| !o.is(&cand.id)) {
        // El candidato rompe a uno instalado
        for (id, p) in &cand.breaks {
            if o.is(id) && matches_any(&o.version, p) {
                return Some(format!("no anda con {}", label(o)));
            }
        }
        // Uno instalado rompe al candidato
        for (id, p) in &o.breaks {
            if cand.is(id) && matches_any(&cand.version, p) {
                return Some(format!("{} no anda con esta versión", label(o)));
            }
        }
        // Uno instalado necesita otra versión del candidato
        for (id, p) in &o.depends {
            if cand.is(id) && !matches_any(&cand.version, p) {
                return Some(format!("{} necesita otra versión ({})", label(o), p.join(" o ")));
            }
        }
        // El candidato necesita otra versión de uno instalado
        for (id, p) in &cand.depends {
            if !is_platform(id) && o.is(id) && !matches_any(&o.version, p) {
                return Some(if o.id == "fabricloader" {
                    format!("necesita Fabric Loader {} (el perfil tiene {})", p.join(" o "), o.version)
                } else {
                    format!("necesita otra versión de {} ({})", label(o), p.join(" o "))
                });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn mc_compat_rangos() {
        let m = |preds: &[&str]| ModMeta { depends: [("minecraft".to_string(), preds.iter().map(|s| s.to_string()).collect())].into(), ..Default::default() };
        assert_eq!(super::mc_compat(&m(&[">=1.21 <1.21.5"]), "1.21.4"), Some(true));
        assert_eq!(super::mc_compat(&m(&[">=1.21 <1.21.5"]), "1.21.10"), Some(false));
        let maven = super::maven_to_preds("[1.20.1,1.21)");
        let mm = ModMeta { depends: [("minecraft".to_string(), maven)].into(), ..Default::default() };
        assert_eq!(super::mc_compat(&mm, "1.20.6"), Some(true));
        assert_eq!(super::mc_compat(&mm, "1.21"), Some(false));
        assert_eq!(super::mc_compat(&ModMeta::default(), "1.21"), None);
        assert_eq!(super::mc_compat(&m(&[]), "1.21"), None);
    }

    use super::*;

    fn m(id: &str, ver: &str, breaks: &[(&str, &str)], depends: &[(&str, &str)]) -> ModMeta {
        ModMeta {
            id: id.into(),
            version: ver.into(),
            name: id.into(),
            breaks: breaks.iter().map(|(k, v)| (k.to_string(), vec![v.to_string()])).collect(),
            depends: depends.iter().map(|(k, v)| (k.to_string(), vec![v.to_string()])).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn predicados() {
        assert!(matches_any("0.9.2+mc26.3", &["0.9.x".into()]));
        assert!(!matches_any("0.8.1", &["0.9.x".into()]));
        assert!(matches_any("1.11.7+mc26.3", &["<=1.12.0".into()]));
        assert!(!matches_any("1.12.1", &["<=1.12.0".into()]));
        assert!(matches_any("0.17.2", &[">=0.16.0".into()]));
        assert!(matches_any("1.2.5", &[">=1.2 <1.3".into()]));
        assert!(!matches_any("1.3.0", &[">=1.2 <1.3".into()]));
        assert!(matches_any("1.0.0-beta.2", &["<1.0.0".into()]));
        assert!(matches_any("2.4.1", &["~2.4".into()]));
        assert!(!matches_any("2.5.0", &["~2.4".into()]));
        assert!(matches_any("anything", &["*".into()]));
    }

    #[test]
    fn sodium_rompe_iris() {
        let iris = m("iris", "1.11.7+mc26.3", &[], &[("sodium", "0.9.x")]);
        let sodium_new = m("sodium", "0.9.3+mc26.3", &[("iris", "<=1.12.0")], &[]);
        let sodium_old = m("sodium", "0.9.2+mc26.3", &[], &[]);
        assert!(conflict(&sodium_new, &[iris.clone()]).is_some());
        assert!(conflict(&sodium_old, &[iris.clone()]).is_none());
        // Iris pide sodium 0.9.x: una 0.8 no sirve
        assert!(conflict(&m("sodium", "0.8.0", &[], &[]), &[iris]).is_some());
    }

    /// Caso real (perfil 26.3): Sodium Extra 0.9.6 pide Sodium 0.9.3 exacto y Fabric Loader ≥ 0.20.1.
    #[test]
    fn sodium_extra_pide_loader_y_sodium_exacto() {
        let se = m("sodium-extra", "0.9.6+mc26.3", &[], &[("sodium", "0.9.3+mc26.3"), ("fabricloader", ">=0.20.1"), ("minecraft", "26.3")]);
        let sodium = m("sodium", "0.9.2+mc26.3", &[], &[]);
        let r = conflict(&se, &[sodium.clone(), loader_meta("0.20.1")]).unwrap();
        assert!(r.contains("sodium 0.9.2"), "{r}");
        let sodium3 = m("sodium", "0.9.3+mc26.3", &[], &[]);
        let r = conflict(&se, &[sodium3.clone(), loader_meta("0.19.5")]).unwrap();
        assert!(r.contains("Fabric Loader"), "{r}");
        assert!(conflict(&se, &[sodium3, loader_meta("0.20.1")]).is_none());
    }

    #[test]
    fn rangos_maven() {
        assert_eq!(maven_to_preds("[1.20.1,1.21)"), vec![">=1.20.1 <1.21"]);
        assert_eq!(maven_to_preds("[47,)"), vec![">=47"]);
        assert_eq!(maven_to_preds("(,2.0]"), vec!["<=2.0"]);
        assert_eq!(maven_to_preds("[1.0]"), vec!["=1.0"]);
        assert_eq!(maven_to_preds("[1,2),[3,4)"), vec![">=1 <2", ">=3 <4"]);
        assert_eq!(maven_to_preds("*"), vec!["*"]);
        assert_eq!(maven_to_preds("1.0"), vec!["*"]);
        assert!(matches_any("47.2.0", &maven_to_preds("[47,)")));
        assert!(!matches_any("46.0.1", &maven_to_preds("[47,)")));
    }

    #[test]
    fn mods_toml_de_forge_y_neoforge() {
        let toml = r#"
modLoader="javafml"
loaderVersion="[47,)"
license="MIT"
[[mods]]
modId="create"
version="${file.jarVersion}"
displayName="Create"
authors="simibubi, Others"
logoFile="logo.png"
description="""Building tools"""
[[dependencies.create]]
modId="forge"
mandatory=true
versionRange="[47.1.3,)"
[[dependencies.create]]
modId="flywheel"
type="required"
versionRange="[1.0,1.1)"
[[dependencies.create]]
modId="optifine"
type="incompatible"
versionRange="[0,)"
"#;
        let (m, d, logo) = parse_toml(toml, Some("6.0.4")).unwrap();
        assert_eq!((m.id.as_str(), m.version.as_str(), m.name.as_str()), ("create", "6.0.4", "Create"));
        assert_eq!(d.authors, ["simibubi", "Others"]);
        assert_eq!(logo.as_deref(), Some("logo.png"));
        assert_eq!(m.depends["flywheel"], vec![">=1.0 <1.1"]);
        // Flywheel 1.1 ya no anda; con Forge 47.0 tampoco.
        let fw = ModMeta { id: "flywheel".into(), version: "1.1.0".into(), name: "Flywheel".into(), ..Default::default() };
        assert!(conflict(&m, &[fw]).unwrap().contains("Flywheel"));
        assert!(conflict(&m, &[loader_meta_for("forge", "47.0.0").unwrap()]).is_some());
        assert!(conflict(&m, &[loader_meta_for("forge", "47.2.0").unwrap()]).is_none());
        assert!(m.breaks.contains_key("optifine"));
    }

    #[test]
    fn quilt_mod_json() {
        let v: Value = serde_json::from_str(r#"{"quilt_loader":{"id":"qsl","version":"7.0.0","provides":["fabric-api"],"depends":["quilt_loader",{"id":"minecraft","versions":">=1.20"},{"id":"other","versions":["1.x","2.x"]}],"metadata":{"name":"QSL","contributors":{"Ennui":"Owner"}}}}"#).unwrap();
        let (m, d) = parse_quilt(&v).unwrap();
        assert_eq!(m.provides, ["fabric-api"]);
        assert_eq!(m.depends["other"], vec!["1.x", "2.x"]);
        assert_eq!(d.authors, ["Ennui"]);
    }
}
