//! Metadatos de mods de Fabric (`fabric.mod.json` dentro del jar) y comparación de versiones
//! con la sintaxis de Fabric: `*`, `1.2.x`, `>=1.2`, `<1.3`, `~1.2`, `^1.2`, `=1.2`, rangos
//! separados por espacio (todas deben cumplirse) y listas (alcanza con una).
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

pub fn read_jar(path: &Path) -> Option<ModMeta> {
    let f = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(f).ok()?;
    let mut entry = zip.by_name("fabric.mod.json").ok()?;
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    parse_json(&buf)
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

/// Ids que no son mods del perfil. Fabric Loader sí se revisa si viene en la lista de instalados
/// (`loader_meta`): un mod puede pedir un loader más nuevo que el del perfil.
fn is_platform(id: &str) -> bool {
    matches!(id, "minecraft" | "java" | "quilt_loader")
}

/// Fabric Loader del perfil como si fuera un mod más, para revisar lo que piden los mods.
pub fn loader_meta(version: &str) -> ModMeta {
    ModMeta { id: "fabricloader".into(), version: version.into(), name: "Fabric Loader".into(), ..Default::default() }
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
}
