//! Cuenta de Microsoft → Xbox Live → XSTS → Minecraft Services.
//!
//! - Login en el navegador del sistema con OAuth 2.0 + PKCE y redirección a `http://localhost:<puerto>`.
//!   Quark nunca ve la contraseña: solo recibe un código que canjea por tokens.
//! - El refresh token de Microsoft se guarda en el Administrador de credenciales de Windows.
//!   El token de Minecraft (24 h) vive solo en memoria y se renueva al lanzar.
//! - Hasta que Mojang apruebe la app, `login_with_xbox` responde 403: la cuenta queda
//!   "esperando aprobación" con todo lo anterior funcionando.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const CLIENT_ID: &str = "40687c99-10ab-47ef-9d55-67aa1386aae9";
const AUTHORIZE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
const TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";
const KEYRING_SERVICE: &str = "Quark";
const KEYRING_REFRESH: &str = "microsoft-refresh";
const LOGIN_TIMEOUT: Duration = Duration::from_secs(300);

// ---------------------------------------------------------------------------
// Tipos
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AccountStatus {
    /// Tiene Minecraft Java y se puede jugar.
    Ready,
    /// Microsoft y Xbox andan; falta que Mojang apruebe la app (403).
    PendingMojang,
    /// La cuenta no tiene Minecraft Java.
    NoGame,
}

/// Lo que se guarda en disco (`account.json`). Sin tokens.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub gamertag: String,
    pub xuid: String,
    pub status: AccountStatus,
    pub mc_uuid: Option<String>,
    pub mc_name: Option<String>,
    pub skin_url: Option<String>,
    pub updated_at: u64,
}

impl Account {
    pub fn display_name(&self) -> &str {
        self.mc_name.as_deref().unwrap_or(&self.gamertag)
    }
}

/// Token de Minecraft en memoria.
#[derive(Debug, Clone)]
pub struct McSession {
    pub token: String,
    pub expires_at: std::time::Instant,
}

/// Paso del login, para que la UI prenda las luces en orden.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    /// browser · microsoft · xbox · minecraft · profile
    pub step: &'static str,
    /// active · done · error · waiting
    pub state: &'static str,
}

pub type OnStep<'a> = &'a (dyn Fn(Step) + Send + Sync);

/// Error tipado: Mojang todavía no habilitó la app.
#[derive(Debug)]
pub struct MojangPending;
impl std::fmt::Display for MojangPending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mojang todavía no aprobó a Quark para usar la API de Minecraft")
    }
}
impl std::error::Error for MojangPending {}

// ---------------------------------------------------------------------------
// Guardado
// ---------------------------------------------------------------------------

fn keyring_entry() -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_REFRESH).context("No se pudo abrir el Administrador de credenciales")
}

fn save_refresh(token: &str) -> Result<()> {
    keyring_entry()?.set_password(token).context("No se pudo guardar la sesión en el Administrador de credenciales")
}

fn load_refresh() -> Result<Option<String>> {
    match keyring_entry()?.get_password() {
        Ok(t) => Ok(Some(t)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("No se pudo leer la sesión del Administrador de credenciales"),
    }
}

pub fn load_account(root: &Path) -> Option<Account> {
    let bytes = std::fs::read(root.join("account.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_account(root: &Path, a: &Account) -> Result<()> {
    std::fs::write(root.join("account.json"), serde_json::to_vec_pretty(a)?)?;
    Ok(())
}

pub fn logout(root: &Path) -> Result<()> {
    match keyring_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(e).context("No se pudo borrar la sesión del Administrador de credenciales"),
    }
    let _ = std::fs::remove_file(root.join("account.json"));
    Ok(())
}

// ---------------------------------------------------------------------------
// Paso 1: Microsoft con PKCE y redirección local
// ---------------------------------------------------------------------------

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random_token(n: usize) -> String {
    let bytes: Vec<u8> = (0..n).map(|_| rand::random::<u8>()).collect();
    b64url(&bytes)
}

const DONE_PAGE: &str = r#"<!doctype html><html lang="es"><meta charset="utf-8"><title>Quark</title>
<body style="margin:0;height:100vh;display:grid;place-items:center;background:#080a0f;color:#f3f6fc;font-family:'Segoe UI Variable','Segoe UI',sans-serif">
<div style="text-align:center"><div style="font:700 11px Consolas,monospace;letter-spacing:.16em;color:#9fb0ff">QUARK</div>
<h1 style="font-size:22px;margin:10px 0 6px">__TITLE__</h1><p style="color:#93a0b8;font-size:13px;margin:0">__TEXT__</p></div></body></html>"#;

fn page(title: &str, text: &str) -> String {
    DONE_PAGE.replace("__TITLE__", title).replace("__TEXT__", text)
}

async fn respond(stream: &mut tokio::net::TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// Espera la vuelta del navegador. Devuelve el `code`.
async fn wait_for_code(listeners: Vec<TcpListener>, state: &str) -> Result<String> {
    loop {
        // Acepta en cualquiera de los dos (IPv4 o IPv6: "localhost" puede resolver a los dos).
        let accept = futures_util::future::select_all(listeners.iter().map(|l| Box::pin(l.accept())));
        let (res, _, _) = accept.await;
        let (mut stream, _) = res?;

        let mut buf = vec![0u8; 8192];
        let mut len = 0;
        while len < buf.len() {
            let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf[len..])).await.unwrap_or(Ok(0))?;
            if n == 0 {
                break;
            }
            len += n;
            if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let req = String::from_utf8_lossy(&buf[..len]);
        let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
        let url = url::Url::parse(&format!("http://localhost{path}"))?;
        let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();

        if let Some(err) = q.get("error") {
            respond(&mut stream, "200 OK", &page("No se inició sesión", "Podés cerrar esta pestaña y volver a Quark.")).await;
            if err == "access_denied" {
                bail!("Cancelaste el inicio de sesión en Microsoft");
            }
            bail!("Microsoft rechazó el inicio de sesión: {}", q.get("error_description").map(String::as_str).unwrap_or(err));
        }
        let Some(code) = q.get("code") else {
            respond(&mut stream, "404 Not Found", "").await; // favicon y otros
            continue;
        };
        if q.get("state").map(String::as_str) != Some(state) {
            respond(&mut stream, "400 Bad Request", &page("Algo no coincide", "Volvé a Quark e intentá de nuevo.")).await;
            bail!("La respuesta de Microsoft no corresponde a este inicio de sesión");
        }
        respond(&mut stream, "200 OK", &page("Listo", "Ya podés cerrar esta pestaña y volver a Quark.")).await;
        return Ok(code.clone());
    }
}

#[derive(Deserialize)]
struct MsTokens {
    access_token: String,
    refresh_token: Option<String>,
}

async fn ms_token(client: &reqwest::Client, form: &[(&str, &str)]) -> Result<MsTokens> {
    let resp = client.post(TOKEN_URL).form(form).send().await.context("No hay conexión con Microsoft")?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_default();
    if !status.is_success() {
        let desc = body["error_description"].as_str().or(body["error"].as_str()).unwrap_or("error desconocido");
        bail!("Microsoft respondió {status}: {}", desc.lines().next().unwrap_or(desc));
    }
    Ok(serde_json::from_value(body)?)
}

/// Abre el navegador y espera el login. `cancel` corta la espera.
pub async fn login_microsoft(
    client: &reqwest::Client,
    cancel: tokio::sync::oneshot::Receiver<()>,
    on_step: OnStep<'_>,
) -> Result<String> {
    let v4 = TcpListener::bind("127.0.0.1:0").await.context("No se pudo abrir un puerto local")?;
    let port = v4.local_addr()?.port();
    let mut listeners = vec![v4];
    if let Ok(v6) = TcpListener::bind(("::1", port)).await {
        listeners.push(v6);
    }
    let redirect = format!("http://localhost:{port}");

    let verifier = random_token(48);
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let state = random_token(16);

    let mut url = url::Url::parse(AUTHORIZE_URL)?;
    url.query_pairs_mut()
        .append_pair("client_id", CLIENT_ID)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("prompt", "select_account");

    on_step(Step { step: "browser", state: "active" });
    open::that_detached(url.as_str()).context("No se pudo abrir el navegador")?;

    let code = tokio::select! {
        r = tokio::time::timeout(LOGIN_TIMEOUT, wait_for_code(listeners, &state)) =>
            r.map_err(|_| anyhow!("Pasaron 5 minutos sin respuesta del navegador"))??,
        _ = cancel => bail!("Inicio de sesión cancelado"),
    };
    on_step(Step { step: "browser", state: "done" });

    on_step(Step { step: "microsoft", state: "active" });
    let tokens = ms_token(
        client,
        &[
            ("client_id", CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &redirect),
            ("code_verifier", &verifier),
            ("scope", SCOPE),
        ],
    )
    .await?;
    if let Some(r) = &tokens.refresh_token {
        save_refresh(r)?;
    }
    on_step(Step { step: "microsoft", state: "done" });
    Ok(tokens.access_token)
}

/// Pide un access token nuevo con el refresh guardado (que Microsoft rota en cada uso).
pub async fn refresh_microsoft(client: &reqwest::Client) -> Result<String> {
    let refresh = load_refresh()?.ok_or_else(|| anyhow!("Iniciá sesión con tu cuenta de Microsoft"))?;
    let tokens = ms_token(
        client,
        &[("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", &refresh), ("scope", SCOPE)],
    )
    .await
    .context("La sesión de Microsoft venció: volvé a iniciar sesión")?;
    if let Some(r) = &tokens.refresh_token {
        save_refresh(r)?;
    }
    Ok(tokens.access_token)
}

// ---------------------------------------------------------------------------
// Pasos 2–4: Xbox Live, XSTS y Minecraft
// ---------------------------------------------------------------------------

fn xerr_message(xerr: u64) -> String {
    match xerr {
        2148916233 => "Esta cuenta de Microsoft no tiene perfil de Xbox. Entrá una vez a xbox.com para crearlo y volvé a intentar.".into(),
        2148916235 => "Xbox Live no está disponible en el país de esta cuenta.".into(),
        2148916236 | 2148916237 => "La cuenta necesita verificación de edad en xbox.com antes de jugar.".into(),
        2148916238 => "Es una cuenta de menor: un adulto tiene que agregarla a un grupo familiar de Microsoft.".into(),
        other => format!("Xbox rechazó la cuenta (XErr {other})"),
    }
}

async fn xbox_post(client: &reqwest::Client, url: &str, body: Value) -> Result<Value> {
    let resp = client
        .post(url)
        .header("x-xbl-contract-version", "1")
        .json(&body)
        .send()
        .await
        .context("No hay conexión con Xbox Live")?;
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or_default();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        if let Some(x) = v["XErr"].as_u64() {
            bail!(xerr_message(x));
        }
    }
    if !status.is_success() {
        bail!("Xbox Live respondió {status}");
    }
    Ok(v)
}

struct Xsts {
    token: String,
    uhs: String,
}

async fn xsts(client: &reqwest::Client, xbl: &str, relying_party: &str) -> Result<(Xsts, Value)> {
    let v = xbox_post(
        client,
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl] },
            "RelyingParty": relying_party,
            "TokenType": "JWT"
        }),
    )
    .await?;
    let claims = v["DisplayClaims"]["xui"][0].clone();
    Ok((
        Xsts {
            token: v["Token"].as_str().context("XSTS sin token")?.into(),
            uhs: claims["uhs"].as_str().context("XSTS sin uhs")?.into(),
        },
        claims,
    ))
}

/// Recorre Xbox → XSTS → Minecraft. Devuelve la cuenta y, si Mojang lo permite, el token del juego.
pub async fn chain(
    client: &reqwest::Client,
    ms_access: &str,
    on_step: OnStep<'_>,
) -> Result<(Account, Option<McSession>)> {
    on_step(Step { step: "xbox", state: "active" });
    let xbl = xbox_post(
        client,
        "https://user.auth.xboxlive.com/user/authenticate",
        json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}") },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
    )
    .await?;
    let xbl_token = xbl["Token"].as_str().context("Xbox Live sin token")?.to_string();

    let (mc_xsts, _) = xsts(client, &xbl_token, "rp://api.minecraftservices.com/").await?;
    // Segundo XSTS solo para leer el gamertag y el XUID.
    let (_, claims) = xsts(client, &xbl_token, "http://xboxlive.com").await?;
    let gamertag = claims["gtg"].as_str().unwrap_or("Cuenta de Microsoft").to_string();
    let xuid = claims["xid"].as_str().unwrap_or("0").to_string();
    on_step(Step { step: "xbox", state: "done" });

    let mut account = Account {
        gamertag,
        xuid,
        status: AccountStatus::PendingMojang,
        mc_uuid: None,
        mc_name: None,
        skin_url: None,
        updated_at: crate::mc::profiles::now_ms(),
    };

    on_step(Step { step: "minecraft", state: "active" });
    let resp = client
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({ "identityToken": format!("XBL3.0 x={};{}", mc_xsts.uhs, mc_xsts.token) }))
        .send()
        .await
        .context("No hay conexión con Minecraft Services")?;
    let status = resp.status();
    if status == reqwest::StatusCode::FORBIDDEN {
        on_step(Step { step: "minecraft", state: "waiting" });
        return Ok((account, None));
    }
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        bail!("Minecraft Services pidió esperar un rato (demasiados intentos)");
    }
    if !status.is_success() {
        bail!("Minecraft Services respondió {status}");
    }
    let v: Value = resp.json().await?;
    let token = v["access_token"].as_str().context("Minecraft Services sin token")?.to_string();
    let expires = v["expires_in"].as_u64().unwrap_or(86400);
    let session = McSession { token: token.clone(), expires_at: std::time::Instant::now() + Duration::from_secs(expires) };
    on_step(Step { step: "minecraft", state: "done" });

    // Perfil: si existe, la cuenta tiene el juego (comprado o por Game Pass).
    on_step(Step { step: "profile", state: "active" });
    let resp = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&token)
        .send()
        .await
        .context("No hay conexión con Minecraft Services")?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        account.status = AccountStatus::NoGame;
        on_step(Step { step: "profile", state: "error" });
        return Ok((account, None));
    }
    let p: Value = resp.error_for_status()?.json().await?;
    account.mc_uuid = p["id"].as_str().map(Into::into);
    account.mc_name = p["name"].as_str().map(Into::into);
    account.skin_url = p["skins"]
        .as_array()
        .and_then(|s| s.iter().find(|x| x["state"] == "ACTIVE").or(s.first()))
        .and_then(|s| s["url"].as_str())
        .map(Into::into);
    account.status = AccountStatus::Ready;
    on_step(Step { step: "profile", state: "done" });
    Ok((account, Some(session)))
}
