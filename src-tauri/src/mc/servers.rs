//! Servidores de un perfil: la lista del juego (`<juego>/servers.dat`), el ping de estado (MOTD,
//! jugadores, ícono, latencia) y la búsqueda de servidores de Modrinth.
//!
//! Ping: protocolo "Server List Ping" (1.7+): handshake con estado 1, pedido de estado, respuesta
//! JSON y un ping para medir la latencia. Una dirección sin puerto se busca primero como registro
//! SRV `_minecraft._tcp.<host>`, igual que el juego.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::modrinth::{self, Cache};
use super::nbt::{self, Nbt};
use super::paths::Paths;
use super::shots::safe;

// ---------------------------------------------------------------------------
// servers.dat
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub name: String,
    pub address: String,
    /// Último ícono que guardó el juego (`data:image/png;base64,…`).
    pub icon: Option<String>,
}

fn file(paths: &Paths, profile: &str) -> Result<PathBuf> {
    safe(profile)?;
    Ok(paths.game_dir(profile).join("servers.dat"))
}

fn load(paths: &Paths, profile: &str) -> Result<(String, Nbt)> {
    match std::fs::read(file(paths, profile)?) {
        Ok(b) => nbt::read(&b).context("servers.dat dañado"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((String::new(), Nbt::Compound(vec![("servers".into(), Nbt::List(10, vec![]))]))),
        Err(e) => Err(e.into()),
    }
}

fn entries(root: &Nbt) -> Vec<Nbt> {
    match root.get("servers") {
        Some(Nbt::List(_, v)) => v.clone(),
        _ => Vec::new(),
    }
}

/// Se guarda como el juego: copia del anterior en `servers.dat_old` y escritura atómica.
fn store(paths: &Paths, profile: &str, name: &str, mut root: Nbt, list: Vec<Nbt>) -> Result<()> {
    let path = file(paths, profile)?;
    root.set("servers", Nbt::List(10, list));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if path.exists() {
        let _ = std::fs::copy(&path, path.with_file_name("servers.dat_old"));
    }
    let tmp = path.with_file_name("servers.dat.quark-tmp");
    std::fs::write(&tmp, nbt::write(name, &root))?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Servidores de la lista del juego, en su orden. Los "ocultos" (los que agrega el juego al entrar
/// por un link, sin guardarlos) no se muestran.
pub fn list(paths: &Paths, profile: &str) -> Result<Vec<Saved>> {
    let (_, root) = load(paths, profile)?;
    Ok(entries(&root)
        .iter()
        .filter(|s| !matches!(s.get("hidden"), Some(Nbt::Byte(1))))
        .filter_map(|s| {
            let address = s.get("ip")?.as_str()?.trim().to_string();
            if address.is_empty() {
                return None;
            }
            let name = s.get("name").and_then(Nbt::as_str).filter(|n| !n.trim().is_empty()).unwrap_or(&address).to_string();
            let icon = s.get("icon").and_then(Nbt::as_str).filter(|i| !i.is_empty()).map(|i| format!("data:image/png;base64,{i}"));
            Some(Saved { name, address, icon })
        })
        .collect())
}

/// Dirección razonable: host o IP, con puerto opcional (`[::1]:25565` también).
pub fn valid_address(a: &str) -> bool {
    let a = a.trim();
    !a.is_empty() && a.len() <= 255 && a.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c))
}

/// Agrega un servidor al final de la lista (como el juego). Si la dirección ya está, no hace nada.
pub fn add(paths: &Paths, profile: &str, name: &str, address: &str) -> Result<()> {
    let address = address.trim();
    if !valid_address(address) {
        bail!("Esa dirección no parece la de un servidor: {address}");
    }
    let name = name.trim();
    let (root_name, root) = load(paths, profile)?;
    let mut all = entries(&root);
    if all.iter().any(|s| s.get("ip").and_then(Nbt::as_str).is_some_and(|ip| ip.trim().eq_ignore_ascii_case(address))) {
        return Ok(());
    }
    all.push(Nbt::Compound(vec![
        ("ip".into(), Nbt::Str(address.into())),
        ("name".into(), Nbt::Str(if name.is_empty() { address.into() } else { name.chars().take(64).collect() })),
    ]));
    store(paths, profile, &root_name, root, all)
}

pub fn remove(paths: &Paths, profile: &str, address: &str) -> Result<()> {
    let (root_name, root) = load(paths, profile)?;
    let all = entries(&root);
    let keep: Vec<Nbt> = all.iter().filter(|s| !s.get("ip").and_then(Nbt::as_str).is_some_and(|ip| ip.trim().eq_ignore_ascii_case(address.trim()))).cloned().collect();
    if keep.len() == all.len() {
        return Ok(());
    }
    store(paths, profile, &root_name, root, keep)
}

// ---------------------------------------------------------------------------
// Ping
// ---------------------------------------------------------------------------

/// Un pedazo del MOTD con su estilo (color en hex).
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub text: String,
    pub color: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub underline: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub strike: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub motd: Vec<Span>,
    pub players_online: i64,
    pub players_max: i64,
    /// "Paper 1.21.4", "Velocity 3.3.0-1.8.x-26.3"…
    pub version: String,
    pub protocol: i64,
    /// `data:image/png;base64,…`
    pub icon: Option<String>,
    pub latency_ms: u64,
}

const DEFAULT_PORT: u16 = 25565;
const TIMEOUT: Duration = Duration::from_secs(6);

/// `host`, `host:puerto`, `[ipv6]:puerto`, `ipv6` → (host, puerto si vino).
pub fn split_address(a: &str) -> (String, Option<u16>) {
    let a = a.trim();
    if let Some(rest) = a.strip_prefix('[') {
        if let Some((h, p)) = rest.split_once(']') {
            return (h.to_string(), p.strip_prefix(':').and_then(|p| p.parse().ok()));
        }
    }
    match a.rsplit_once(':') {
        // Más de un ':' sin corchetes: es una IPv6 sola.
        Some((h, p)) if !h.contains(':') => (h.to_string(), p.parse().ok()),
        _ => (a.to_string(), None),
    }
}

/// Adónde conectarse de verdad: si no vino puerto y el host tiene SRV, el destino del SRV.
async fn resolve(address: &str) -> (String, u16) {
    let (host, port) = split_address(address);
    if let Some(p) = port {
        return (host, p);
    }
    if host.parse::<std::net::IpAddr>().is_err() {
        if let Some(found) = srv(&host).await {
            return found;
        }
    }
    (host, DEFAULT_PORT)
}

async fn srv(host: &str) -> Option<(String, u16)> {
    use hickory_resolver::Resolver;
    use hickory_resolver::proto::rr::RData;
    let resolver = Resolver::builder_tokio().ok()?.build().ok()?;
    let lookup = tokio::time::timeout(Duration::from_secs(3), resolver.srv_lookup(format!("_minecraft._tcp.{host}."))).await.ok()?.ok()?;
    let best = lookup
        .answers()
        .iter()
        .filter_map(|r| if let RData::SRV(s) = &r.data { Some(s.clone()) } else { None })
        .min_by_key(|s| (s.priority, std::cmp::Reverse(s.weight)))?;
    let target = best.target.to_utf8();
    Some((target.trim_end_matches('.').to_string(), best.port))
}

fn put_varint(out: &mut Vec<u8>, mut v: i32) {
    loop {
        let mut b = (v & 0x7F) as u8;
        v = ((v as u32) >> 7) as i32;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn packet(id: i32, body: &[u8]) -> Vec<u8> {
    let mut inner = Vec::new();
    put_varint(&mut inner, id);
    inner.extend(body);
    let mut out = Vec::new();
    put_varint(&mut out, inner.len() as i32);
    out.extend(inner);
    out
}

async fn read_varint<R: AsyncReadExt + Unpin>(r: &mut R) -> Result<i32> {
    let mut v: u32 = 0;
    for i in 0..5 {
        let b = r.read_u8().await?;
        v |= ((b & 0x7F) as u32) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(v as i32);
        }
    }
    bail!("respuesta del servidor inválida")
}

fn varint_from(b: &[u8], i: &mut usize) -> Result<i32> {
    let mut v: u32 = 0;
    for k in 0..5 {
        let byte = *b.get(*i).ok_or_else(|| anyhow!("respuesta cortada"))?;
        *i += 1;
        v |= ((byte & 0x7F) as u32) << (7 * k);
        if byte & 0x80 == 0 {
            return Ok(v as i32);
        }
    }
    bail!("respuesta del servidor inválida")
}

/// Lee un paquete entero: (id, cuerpo). Tope de 4 MB (el ícono viene adentro).
async fn read_packet<R: AsyncReadExt + Unpin>(r: &mut R) -> Result<(i32, Vec<u8>)> {
    let len = read_varint(r).await?;
    if !(1..=4 * 1024 * 1024).contains(&len) {
        bail!("respuesta del servidor inválida");
    }
    let mut buf = vec![0; len as usize];
    r.read_exact(&mut buf).await?;
    let mut i = 0;
    let id = varint_from(&buf, &mut i)?;
    Ok((id, buf[i..].to_vec()))
}

/// Estado de un servidor. Error = no respondió (apagado, dirección mala o versión muy vieja).
pub async fn ping(address: &str) -> Result<Status> {
    if !valid_address(address) {
        bail!("Dirección inválida");
    }
    tokio::time::timeout(TIMEOUT, ping_inner(address)).await.map_err(|_| anyhow!("No responde"))?
}

async fn ping_inner(address: &str) -> Result<Status> {
    let (host, port) = resolve(address).await;
    let start = Instant::now();
    let mut s = tokio::net::TcpStream::connect((host.as_str(), port)).await.map_err(|_| anyhow!("No responde"))?;
    let connect_ms = start.elapsed().as_millis() as u64;
    s.set_nodelay(true)?;

    let mut hs = Vec::new();
    put_varint(&mut hs, -1); // versión de protocolo: "cualquiera", para el estado
    put_varint(&mut hs, host.len() as i32);
    hs.extend(host.as_bytes());
    hs.extend(port.to_be_bytes());
    put_varint(&mut hs, 1); // estado
    let mut out = packet(0, &hs);
    out.extend(packet(0, &[]));
    s.write_all(&out).await?;

    let (id, body) = read_packet(&mut s).await?;
    if id != 0 {
        bail!("respuesta del servidor inválida");
    }
    let mut i = 0;
    let n = varint_from(&body, &mut i)?;
    let json = body.get(i..i + n.max(0) as usize).ok_or_else(|| anyhow!("respuesta cortada"))?;
    let v: Value = serde_json::from_slice(json).context("respuesta del servidor inválida")?;

    // Latencia: el ping de verdad; si el servidor corta después del estado, la de conectarse.
    let t = Instant::now();
    let payload = 0x5155_4152_4bi64.to_be_bytes();
    let latency_ms = match async {
        s.write_all(&packet(1, &payload)).await?;
        let (id, body) = read_packet(&mut s).await?;
        anyhow::ensure!(id == 1 && body == payload);
        Ok::<_, anyhow::Error>(())
    }
    .await
    {
        Ok(()) => t.elapsed().as_millis() as u64,
        Err(_) => connect_ms,
    };
    Ok(status_from(&v, latency_ms))
}

fn status_from(v: &Value, latency_ms: u64) -> Status {
    let icon = v["favicon"].as_str().filter(|f| f.starts_with("data:image/png;base64,")).map(|f| f.replace('\n', ""));
    Status {
        motd: motd(&v["description"]),
        players_online: v["players"]["online"].as_i64().unwrap_or(0),
        players_max: v["players"]["max"].as_i64().unwrap_or(0),
        version: strip_codes(v["version"]["name"].as_str().unwrap_or("")),
        protocol: v["version"]["protocol"].as_i64().unwrap_or(-1),
        icon,
        latency_ms,
    }
}

// ---------------------------------------------------------------------------
// MOTD: componentes de texto (JSON) y códigos § viejos → pedazos con estilo
// ---------------------------------------------------------------------------

fn named_color(name: &str) -> Option<&'static str> {
    Some(match name {
        "black" => "#000000",
        "dark_blue" => "#0000AA",
        "dark_green" => "#00AA00",
        "dark_aqua" => "#00AAAA",
        "dark_red" => "#AA0000",
        "dark_purple" => "#AA00AA",
        "gold" => "#FFAA00",
        "gray" => "#AAAAAA",
        "dark_gray" => "#555555",
        "blue" => "#5555FF",
        "green" => "#55FF55",
        "aqua" => "#55FFFF",
        "red" => "#FF5555",
        "light_purple" => "#FF55FF",
        "yellow" => "#FFFF55",
        "white" => "#FFFFFF",
        _ => return None,
    })
}

fn code_color(c: char) -> Option<&'static str> {
    const NAMES: [&str; 16] = [
        "black", "dark_blue", "dark_green", "dark_aqua", "dark_red", "dark_purple", "gold", "gray",
        "dark_gray", "blue", "green", "aqua", "red", "light_purple", "yellow", "white",
    ];
    c.to_digit(16).and_then(|d| named_color(NAMES[d as usize]))
}

fn color_value(c: &str) -> Option<String> {
    if c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()) {
        return Some(c.to_uppercase());
    }
    named_color(c).map(String::from)
}

/// Texto con códigos `§` (y el estilo con el que arranca) → pedazos.
fn legacy(text: &str, base: &Span, out: &mut Vec<Span>) {
    let mut cur = Span { text: String::new(), ..base.clone() };
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '§' {
            cur.text.push(c);
            continue;
        }
        let Some(code) = chars.next().map(|c| c.to_ascii_lowercase()) else { break };
        if !cur.text.is_empty() {
            out.push(cur.clone());
            cur.text.clear();
        }
        match code {
            'l' => cur.bold = true,
            'o' => cur.italic = true,
            'n' => cur.underline = true,
            'm' => cur.strike = true,
            'k' => {}
            'r' => cur = Span::default(),
            c => {
                if let Some(col) = code_color(c) {
                    // Un color nuevo borra el formato, como en el juego.
                    cur = Span { color: Some(col.into()), ..Span::default() };
                }
            }
        }
    }
    if !cur.text.is_empty() {
        out.push(cur);
    }
}

fn component(v: &Value, parent: &Span, out: &mut Vec<Span>, depth: u32) {
    if depth > 32 {
        return;
    }
    match v {
        Value::String(s) => legacy(s, parent, out),
        Value::Array(a) => {
            for x in a {
                component(x, parent, out, depth + 1);
            }
        }
        Value::Object(o) => {
            let mut st = parent.clone();
            st.text.clear();
            if let Some(c) = o.get("color").and_then(Value::as_str).and_then(color_value) {
                st.color = Some(c);
            }
            let flag = |k: &str, cur: bool| o.get(k).and_then(Value::as_bool).unwrap_or(cur);
            st.bold = flag("bold", st.bold);
            st.italic = flag("italic", st.italic);
            st.underline = flag("underlined", st.underline);
            st.strike = flag("strikethrough", st.strike);
            let text = o.get("text").and_then(Value::as_str).or_else(|| o.get("translate").and_then(Value::as_str)).unwrap_or("");
            legacy(text, &st, out);
            if let Some(extra) = o.get("extra") {
                component(extra, &st, out, depth + 1);
            }
        }
        _ => {}
    }
}

/// MOTD → pedazos con estilo, juntando los vecinos iguales. Como mucho dos líneas.
pub fn motd(v: &Value) -> Vec<Span> {
    let mut raw = Vec::new();
    component(v, &Span::default(), &mut raw, 0);
    let mut out: Vec<Span> = Vec::new();
    let mut lines = 0;
    for mut s in raw {
        if lines >= 2 {
            break;
        }
        if let Some(pos) = s.text.match_indices('\n').nth(1 - lines).map(|(p, _)| p) {
            s.text.truncate(pos);
            lines = 2;
        } else {
            lines += s.text.matches('\n').count();
        }
        match out.last_mut() {
            Some(l) if Span { text: String::new(), ..l.clone() } == Span { text: String::new(), ..s.clone() } => l.text.push_str(&s.text),
            _ if s.text.is_empty() => {}
            _ => out.push(s),
        }
    }
    out
}

pub fn strip_codes(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Ícono que se guarda en servers.dat (base64 sin prefijo), para que el juego lo muestre también
// ---------------------------------------------------------------------------

/// Guarda el ícono del ping en la lista (el juego hace lo mismo al refrescar).
pub fn save_icon(paths: &Paths, profile: &str, address: &str, data_url: &str) -> Result<()> {
    let Some(b64) = data_url.strip_prefix("data:image/png;base64,") else { return Ok(()) };
    if base64::engine::general_purpose::STANDARD.decode(b64).is_err() {
        return Ok(());
    }
    let (root_name, root) = load(paths, profile)?;
    let mut all = entries(&root);
    let mut changed = false;
    for s in all.iter_mut() {
        if s.get("ip").and_then(Nbt::as_str).is_some_and(|ip| ip.trim().eq_ignore_ascii_case(address.trim())) && s.get("icon").and_then(Nbt::as_str) != Some(b64) {
            s.set("icon", Nbt::Str(b64.to_string()));
            changed = true;
        }
    }
    if changed {
        store(paths, profile, &root_name, root, all)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Servidores de Modrinth
// ---------------------------------------------------------------------------

const API_V3: &str = "https://api.modrinth.com/v3";

/// Qué pide el servidor para entrar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Content {
    /// Un modpack de Modrinth: se instala como perfil nuevo.
    #[serde(rename_all = "camelCase")]
    Modpack { project_id: String, version_id: String, name: String, icon_url: Option<String> },
    /// Minecraft sin mods, en alguna de estas versiones.
    #[serde(rename_all = "camelCase")]
    Vanilla { versions: Vec<String>, recommended: Option<String> },
    /// No lo dice.
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listing {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub address: String,
    pub content: Content,
    /// Del último ping de Modrinth (puede tener unos minutos). `None`: no respondió.
    pub players_online: Option<i64>,
    pub players_max: Option<i64>,
    pub version: Option<String>,
    pub country: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListingPage {
    pub hits: Vec<Listing>,
    pub total: u64,
    pub offset: u64,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListingFilters {
    pub categories: Vec<String>,
    pub version: Option<String>,
}

fn facets(f: &ListingFilters) -> Vec<Vec<String>> {
    let ok = |v: &str| !v.is_empty() && v.len() <= 40 && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let mut out = vec![vec!["project_type:minecraft_java_server".to_string()]];
    for c in f.categories.iter().filter(|c| ok(c)) {
        out.push(vec![format!("categories:{c}")]);
    }
    if let Some(v) = f.version.as_deref().filter(|v| ok(v)) {
        out.push(vec![format!("versions:{v}")]);
    }
    out
}

fn content_of(c: &Value) -> Content {
    let s = |k: &str| c[k].as_str().map(String::from);
    match c["kind"].as_str() {
        Some("modpack") => match (s("project_id"), s("version_id")) {
            (Some(project_id), Some(version_id)) => Content::Modpack { project_id, version_id, name: s("project_name").unwrap_or_default(), icon_url: s("project_icon") },
            _ => Content::Unknown,
        },
        Some("vanilla") => Content::Vanilla {
            versions: c["supported_game_versions"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect(),
            recommended: s("recommended_game_version"),
        },
        _ => Content::Unknown,
    }
}

/// Busca servidores (búsqueda de v2) y completa dirección, contenido y jugadores con v3.
pub async fn search(client: &reqwest::Client, cache: &tokio::sync::Mutex<Cache>, query: &str, offset: u64, f: &ListingFilters) -> Result<ListingPage> {
    let facets = serde_json::to_string(&facets(f))?;
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!("{}/search?query={}&facets={}&index={index}&limit=20&offset={offset}", modrinth::API, modrinth::enc(query.trim()), modrinth::enc(&facets));
    let page = modrinth::cached(client, cache, url).await?;
    let hits = page["hits"].as_array().cloned().unwrap_or_default();
    let ids: Vec<&str> = hits.iter().filter_map(|h| h["project_id"].as_str()).collect();
    let details = if ids.is_empty() {
        Value::Array(vec![])
    } else {
        modrinth::cached(client, cache, format!("{API_V3}/projects?ids={}", modrinth::enc(&serde_json::to_string(&ids)?))).await?
    };
    let by_id = |id: &str| details.as_array().and_then(|a| a.iter().find(|p| p["id"].as_str() == Some(id)));
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let out = hits
        .iter()
        .filter_map(|h| {
            let id = h["project_id"].as_str()?;
            let d = by_id(id)?;
            let j = &d["minecraft_java_server"];
            let address = j["address"].as_str().map(str::trim).filter(|a| valid_address(a))?.to_string();
            let ping = &j["ping"]["data"];
            let online = ping["players_online"].as_i64();
            Some(Listing {
                project_id: id.into(),
                slug: s(&h["slug"]),
                title: s(&h["title"]),
                description: s(&h["description"]),
                icon_url: h["icon_url"].as_str().filter(|u| !u.is_empty()).map(Into::into),
                categories: h["display_categories"].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(String::from)).collect(),
                address,
                content: content_of(&j["content"]),
                players_online: online,
                players_max: online.and(ping["players_max"].as_i64()),
                version: ping["version_name"].as_str().filter(|v| !v.is_empty() && *v != "Offline").map(strip_codes),
                country: d["minecraft_server"]["country"].as_str().map(String::from),
            })
        })
        .collect();
    Ok(ListingPage { hits: out, total: page["total_hits"].as_u64().unwrap_or(0), offset })
}

/// Entrar a un servidor al abrir el juego: Quick Play (1.20+) o `--server/--port` (versiones viejas).
pub fn join_args(version: &Value, address: &str) -> Vec<String> {
    let quick = version["arguments"]["game"].as_array().is_some_and(|a| a.iter().any(|x| x.to_string().contains("--quickPlayMultiplayer")));
    if quick {
        return vec!["--quickPlayMultiplayer".into(), address.trim().into()];
    }
    let (host, port) = split_address(address);
    vec!["--server".into(), host, "--port".into(), port.unwrap_or(DEFAULT_PORT).to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones() {
        assert_eq!(split_address("mc.ejemplo.com"), ("mc.ejemplo.com".into(), None));
        assert_eq!(split_address(" mc.ejemplo.com:25570 "), ("mc.ejemplo.com".into(), Some(25570)));
        assert_eq!(split_address("[::1]:25566"), ("::1".into(), Some(25566)));
        assert_eq!(split_address("::1"), ("::1".into(), None));
        assert!(valid_address("151.243.218.20:25665"));
        assert!(!valid_address("mc.com; rm -rf"));
        assert!(!valid_address(""));
        let v = serde_json::json!({"minecraftArguments": "--username x"});
        assert_eq!(join_args(&v, "a.com"), ["--server", "a.com", "--port", "25565"]);
        let v = serde_json::json!({"arguments": {"game": [{"value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"]}]}});
        assert_eq!(join_args(&v, "a.com:1"), ["--quickPlayMultiplayer", "a.com:1"]);
    }

    #[test]
    fn motd_de_componentes_y_codigos() {
        let v = serde_json::json!({"text": "", "extra": [
            {"text": "Hola ", "color": "gold", "bold": true},
            {"text": "mundo", "color": "#12abef"},
            "§cRojo §lgrueso§r normal\nsegunda\ntercera"
        ]});
        let m = motd(&v);
        assert_eq!(m[0], Span { text: "Hola ".into(), color: Some("#FFAA00".into()), bold: true, ..Default::default() });
        assert_eq!(m[1].color.as_deref(), Some("#12ABEF"));
        assert_eq!(m[2], Span { text: "Rojo ".into(), color: Some("#FF5555".into()), ..Default::default() });
        assert!(m[3].bold && m[3].text == "grueso");
        let all: String = m.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(all, "Hola mundoRojo grueso normal\nsegunda");
        assert_eq!(motd(&serde_json::json!("§aVerde")), vec![Span { text: "Verde".into(), color: Some("#55FF55".into()), ..Default::default() }]);
    }

    #[test]
    fn servers_dat_agregar_quitar_y_conservar_campos() {
        let root = std::env::temp_dir().join(format!("quark-servers-{}", super::super::profiles::now_ms()));
        let paths = Paths::new(root.clone());
        std::fs::create_dir_all(paths.game_dir("p")).unwrap();
        assert!(list(&paths, "p").unwrap().is_empty());
        // Uno que escribió el juego, con campos que Quark no conoce.
        let game = Nbt::Compound(vec![("servers".into(), Nbt::List(10, vec![
            Nbt::Compound(vec![("ip".into(), Nbt::Str("viejo.net".into())), ("name".into(), Nbt::Str("Viejo".into())), ("acceptTextures".into(), Nbt::Byte(1))]),
            Nbt::Compound(vec![("ip".into(), Nbt::Str("oculto.net".into())), ("hidden".into(), Nbt::Byte(1))]),
        ]))]);
        std::fs::write(paths.game_dir("p").join("servers.dat"), nbt::write("", &game)).unwrap();
        add(&paths, "p", "Los pibes", "pibes.com:25570").unwrap();
        add(&paths, "p", "Repetido", "PIBES.com:25570").unwrap();
        assert!(add(&paths, "p", "x", "mal dirección").is_err());
        let l = list(&paths, "p").unwrap();
        assert_eq!(l.iter().map(|s| s.address.as_str()).collect::<Vec<_>>(), ["viejo.net", "pibes.com:25570"]);
        save_icon(&paths, "p", "viejo.net", "data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(list(&paths, "p").unwrap()[0].icon.as_deref(), Some("data:image/png;base64,iVBORw0KGgo="));
        remove(&paths, "p", "viejo.net").unwrap();
        let (_, back) = nbt::read(&std::fs::read(paths.game_dir("p").join("servers.dat")).unwrap()).unwrap();
        let ips: Vec<_> = entries(&back).iter().map(|s| s.get("ip").and_then(Nbt::as_str).unwrap().to_string()).collect();
        assert_eq!(ips, ["oculto.net", "pibes.com:25570"]);
        assert!(paths.game_dir("p").join("servers.dat_old").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
