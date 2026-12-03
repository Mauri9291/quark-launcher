//! Cuentas de Microsoft guardadas. Puede haber varias; una es la activa (la que juega).
//!
//! - `<datos>/accounts.json`: la lista y cuál está activa. Sin tokens.
//! - Administrador de credenciales de Windows: un refresh token por cuenta
//!   (servicio `Quark`, entrada `microsoft-refresh-<id>`).
//! - `<datos>/accounts/<id>/`: lo propio de cada cuenta (aspectos, skins, capas).
//!
//! Antes había una sola cuenta (`account.json` + entrada `microsoft-refresh`): `load` y
//! `migrate_keyring` la pasan al formato nuevo sin pedir de nuevo el login.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const KEYRING_SERVICE: &str = "Quark";
const KEYRING_OLD: &str = "microsoft-refresh";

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

/// Una cuenta (lo que se guarda en disco; sin tokens).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// UUID de Minecraft si lo hay; si no (todavía sin juego), el XUID.
    #[serde(default)]
    pub id: String,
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

/// El id estable de una cuenta: UUID de Minecraft o, si no tiene, XUID.
pub fn final_id(acc: &Account) -> String {
    acc.mc_uuid.clone().filter(|u| !u.is_empty()).unwrap_or_else(|| acc.xuid.clone())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsFile {
    pub active: Option<String>,
    pub accounts: Vec<Account>,
}

fn file(root: &Path) -> PathBuf {
    root.join("accounts.json")
}

/// Carpeta propia de una cuenta.
pub fn dir(root: &Path, id: &str) -> PathBuf {
    root.join("accounts").join(id)
}

/// Lee la lista. Si no existe pero hay un `account.json` viejo, lo migra (y lo borra).
pub fn load(root: &Path) -> AccountsFile {
    if let Ok(bytes) = std::fs::read(file(root)) {
        if let Ok(f) = serde_json::from_slice(&bytes) {
            return f;
        }
    }
    let old = root.join("account.json");
    let Some(mut acc) = std::fs::read(&old).ok().and_then(|b| serde_json::from_slice::<Account>(&b).ok()) else {
        return AccountsFile::default();
    };
    acc.id = final_id(&acc);
    let f = AccountsFile { active: Some(acc.id.clone()), accounts: vec![acc] };
    if save(root, &f).is_ok() {
        let _ = std::fs::remove_file(old);
    }
    f
}

pub fn save(root: &Path, f: &AccountsFile) -> Result<()> {
    std::fs::create_dir_all(root)?;
    let path = file(root);
    let tmp = path.with_extension("json.part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(f)?)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn active(f: &AccountsFile) -> Option<&Account> {
    let id = f.active.as_deref()?;
    f.accounts.iter().find(|a| a.id == id)
}

/// Lo que cambió de id al guardar (`viejo`, `nuevo`), para mover refresh y carpeta.
pub type Renamed = Option<(String, String)>;

/// Agrega o actualiza (por id o por XUID) y la deja activa. Una cuenta que pasa de
/// `pending_mojang` a `ready` cambia de id (XUID → UUID): se reemplaza, no se duplica.
pub fn upsert(f: &mut AccountsFile, mut acc: Account) -> Renamed {
    acc.id = final_id(&acc);
    let pos = f.accounts.iter().position(|a| a.id == acc.id || a.xuid == acc.xuid);
    let renamed = match pos {
        Some(i) => {
            let old = std::mem::replace(&mut f.accounts[i], acc.clone()).id;
            (old != acc.id).then(|| (old, acc.id.clone()))
        }
        None => {
            f.accounts.push(acc.clone());
            None
        }
    };
    f.active = Some(acc.id);
    renamed
}

/// Saca una cuenta. Si era la activa, pasa a la primera que quede (o a ninguna).
pub fn remove(f: &mut AccountsFile, id: &str) {
    f.accounts.retain(|a| a.id != id);
    if f.active.as_deref() == Some(id) || f.active.as_deref().is_some_and(|a| !f.accounts.iter().any(|x| x.id == a)) {
        f.active = f.accounts.first().map(|a| a.id.clone());
    }
}

/// Mueve la carpeta de una cuenta que cambió de id.
pub fn rename_dir(root: &Path, old: &str, new: &str) {
    let (from, to) = (dir(root, old), dir(root, new));
    if from.exists() && !to.exists() {
        let _ = std::fs::rename(from, to);
    }
}

// ---------------------------------------------------------------------------
// Administrador de credenciales
// ---------------------------------------------------------------------------

fn entry(name: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, name).context("No se pudo abrir el Administrador de credenciales")
}

fn entry_name(id: &str) -> String {
    format!("{KEYRING_OLD}-{id}")
}

pub fn save_refresh(id: &str, token: &str) -> Result<()> {
    entry(&entry_name(id))?
        .set_password(token)
        .context("No se pudo guardar la sesión en el Administrador de credenciales")
}

pub fn load_refresh(id: &str) -> Result<Option<String>> {
    match entry(&entry_name(id))?.get_password() {
        Ok(t) => Ok(Some(t)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("No se pudo leer la sesión del Administrador de credenciales"),
    }
}

pub fn delete_refresh(id: &str) -> Result<()> {
    match entry(&entry_name(id))?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e).context("No se pudo borrar la sesión del Administrador de credenciales"),
    }
}

/// Mueve el refresh de una cuenta que cambió de id.
pub fn rename_refresh(old: &str, new: &str) -> Result<()> {
    if let Some(t) = load_refresh(old)? {
        save_refresh(new, &t)?;
        delete_refresh(old)?;
    }
    Ok(())
}

/// Pasa la entrada vieja (`microsoft-refresh`, de cuando había una sola cuenta) a la de `id`.
pub fn migrate_keyring(id: &str) -> Result<()> {
    let old = entry(KEYRING_OLD)?;
    match old.get_password() {
        Ok(t) => {
            if load_refresh(id)?.is_none() {
                save_refresh(id, &t)?;
            }
            let _ = old.delete_credential();
            Ok(())
        }
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e).context("No se pudo leer la sesión vieja del Administrador de credenciales"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("quark-accounts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn acc(xuid: &str, uuid: Option<&str>) -> Account {
        Account {
            id: String::new(),
            gamertag: format!("gt-{xuid}"),
            xuid: xuid.into(),
            status: if uuid.is_some() { AccountStatus::Ready } else { AccountStatus::PendingMojang },
            mc_uuid: uuid.map(Into::into),
            mc_name: uuid.map(|_| "Mauri9291".into()),
            skin_url: None,
            updated_at: 1,
        }
    }

    #[test]
    fn migra_account_json() {
        let root = tmp("migra");
        let old = serde_json::json!({
            "gamertag": "Mauri9291", "xuid": "2535", "status": "ready",
            "mcUuid": "abc", "mcName": "Mauri9291", "skinUrl": null, "updatedAt": 1
        });
        std::fs::write(root.join("account.json"), old.to_string()).unwrap();
        let f = load(&root);
        assert_eq!(f.accounts.len(), 1);
        assert_eq!(f.accounts[0].id, "abc");
        assert_eq!(f.active.as_deref(), Some("abc"));
        assert!(root.join("accounts.json").exists());
        assert!(!root.join("account.json").exists());
        // La segunda vez lee el archivo nuevo.
        assert_eq!(load(&root).accounts.len(), 1);
    }

    #[test]
    fn sin_nada_no_hay_cuentas() {
        let f = load(&tmp("vacio"));
        assert!(f.accounts.is_empty() && f.active.is_none());
    }

    #[test]
    fn upsert_no_duplica() {
        let mut f = AccountsFile::default();
        assert!(upsert(&mut f, acc("x1", None)).is_none());
        assert_eq!(f.accounts[0].id, "x1");
        let renamed = upsert(&mut f, acc("x1", Some("uuid-1")));
        assert_eq!(f.accounts.len(), 1);
        assert_eq!(f.accounts[0].id, "uuid-1");
        assert_eq!(f.active.as_deref(), Some("uuid-1"));
        assert_eq!(renamed, Some(("x1".into(), "uuid-1".into())));
        // Volver a loguear la misma: se actualiza, no cambia de id.
        assert!(upsert(&mut f, acc("x1", Some("uuid-1"))).is_none());
        assert_eq!(f.accounts.len(), 1);
    }

    #[test]
    fn la_nueva_queda_activa() {
        let mut f = AccountsFile::default();
        upsert(&mut f, acc("a", Some("ua")));
        upsert(&mut f, acc("b", Some("ub")));
        assert_eq!(f.accounts.len(), 2);
        assert_eq!(active(&f).unwrap().id, "ub");
    }

    #[test]
    fn remove_activa_pasa_a_la_siguiente() {
        let mut f = AccountsFile::default();
        upsert(&mut f, acc("b", Some("ub")));
        upsert(&mut f, acc("a", Some("ua")));
        f.active = Some("ub".into());
        remove(&mut f, "ub");
        assert_eq!(f.active.as_deref(), Some("ua"));
        remove(&mut f, "ua");
        assert!(f.active.is_none() && f.accounts.is_empty());
    }

    #[test]
    fn final_id_prefiere_uuid() {
        assert_eq!(final_id(&acc("x", Some("u"))), "u");
        assert_eq!(final_id(&acc("x", None)), "x");
    }
}
