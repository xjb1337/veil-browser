use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use uuid::Uuid;
use veil_core::{
    CreateTemplateRequest, FingerprintConfig, KernelEntry, KernelKind, NoiseMode, OsType, Profile,
    ProfileTemplate, ProxyConfig, ProxyProtocol, Result, SecretBox, UpdateProfileRequest,
    UpdateTemplateRequest, VeilError, WebRtcMode,
};

use crate::profile_dir::ProfileDirManager;

const MAX_READ_POOL: usize = 8;

struct ReadConnGuard<'a> {
    pool: &'a Mutex<Vec<Connection>>,
    conn: Option<Connection>,
}

impl Deref for ReadConnGuard<'_> {
    type Target = Connection;

    fn deref(&self) -> &Self::Target {
        self.conn.as_ref().expect("read connection present")
    }
}

impl Drop for ReadConnGuard<'_> {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            if let Ok(mut pool) = self.pool.lock() {
                if pool.len() < MAX_READ_POOL {
                    pool.push(conn);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct Storage {
    write_conn: Arc<Mutex<Connection>>,
    read_pool: Arc<Mutex<Vec<Connection>>>,
    db_path: PathBuf,
    secret: Arc<SecretBox>,
    data_dir: PathBuf,
    dir_manager: ProfileDirManager,
}

impl Storage {
    /// Open or initialize SQLite storage and `master.key` under `data_dir`.
    pub fn open(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("veil.db");
        let key_path = data_dir.join("master.key");

        let secret = Arc::new(SecretBox::load_or_create(&key_path)?);
        let conn = Connection::open(&db_path)
            .map_err(|e| VeilError::Storage(format!("failed to open sqlite db: {e}")))?;

        let storage = Self {
            write_conn: Arc::new(Mutex::new(conn)),
            read_pool: Arc::new(Mutex::new(Vec::new())),
            db_path,
            secret,
            data_dir: data_dir.to_path_buf(),
            dir_manager: ProfileDirManager::new(data_dir),
        };
        storage.migrate()?;
        Ok(storage)
    }

    fn open_read_connection(&self) -> Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.db_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(|e| VeilError::Storage(format!("failed to open sqlite read connection: {e}")))?;
        conn.execute_batch(
            r#"
            PRAGMA busy_timeout = 5000;
            PRAGMA query_only = ON;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -8000;
            "#,
        )
        .map_err(Self::map_err)?;
        Ok(conn)
    }

    fn acquire_read(&self) -> Result<ReadConnGuard<'_>> {
        let existing = {
            let mut pool = self
                .read_pool
                .lock()
                .map_err(|e| VeilError::Storage(e.to_string()))?;
            pool.pop()
        };
        let conn = match existing {
            Some(c) => c,
            None => self.open_read_connection()?,
        };
        Ok(ReadConnGuard {
            pool: &self.read_pool,
            conn: Some(conn),
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn dir_manager(&self) -> &ProfileDirManager {
        &self.dir_manager
    }

    fn map_err<E: std::fmt::Display>(err: E) -> VeilError {
        VeilError::Storage(err.to_string())
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -16000;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                group_name TEXT NOT NULL DEFAULT 'Default',
                notes TEXT NOT NULL DEFAULT '',
                proxy_protocol TEXT NOT NULL,
                proxy_host TEXT NOT NULL DEFAULT '',
                proxy_port INTEGER NOT NULL DEFAULT 0,
                proxy_username TEXT,
                proxy_password_enc TEXT,
                proxy_sync_geo INTEGER NOT NULL DEFAULT 1,
                fingerprint_json TEXT NOT NULL,
                kernel_id TEXT,
                extensions_json TEXT NOT NULL DEFAULT '[]',
                start_url TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                sync_version INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS kernels (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                executable_path TEXT NOT NULL UNIQUE,
                version TEXT NOT NULL DEFAULT '',
                kind TEXT NOT NULL DEFAULT 'standard_chrome',
                is_default INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS templates (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                group_name TEXT NOT NULL DEFAULT 'Default',
                os TEXT NOT NULL DEFAULT 'windows',
                timezone TEXT NOT NULL DEFAULT 'America/New_York',
                languages_json TEXT NOT NULL DEFAULT '["en-US","en"]',
                webrtc_mode TEXT NOT NULL DEFAULT 'disabled',
                canvas_mode TEXT NOT NULL DEFAULT 'noise',
                audio_mode TEXT NOT NULL DEFAULT 'noise',
                client_rects_mode TEXT NOT NULL DEFAULT 'noise',
                proxy_protocol TEXT NOT NULL DEFAULT 'direct',
                proxy_host TEXT NOT NULL DEFAULT '',
                proxy_port INTEGER NOT NULL DEFAULT 0,
                proxy_username TEXT,
                proxy_password_enc TEXT,
                proxy_sync_geo INTEGER NOT NULL DEFAULT 1,
                kernel_id TEXT,
                start_url TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_profiles_updated_at ON profiles(updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_profiles_group_name ON profiles(group_name);
            "#,
        )
        .map_err(Self::map_err)?;
        Ok(())
    }

    fn protocol_to_str(protocol: ProxyProtocol) -> &'static str {
        match protocol {
            ProxyProtocol::Direct => "direct",
            ProxyProtocol::Http => "http",
            ProxyProtocol::Https => "https",
            ProxyProtocol::Socks5 => "socks5",
        }
    }

    fn str_to_protocol(s: &str) -> ProxyProtocol {
        match s {
            "http" => ProxyProtocol::Http,
            "https" => ProxyProtocol::Https,
            "socks5" => ProxyProtocol::Socks5,
            _ => ProxyProtocol::Direct,
        }
    }

    fn kind_to_str(kind: KernelKind) -> &'static str {
        match kind {
            KernelKind::StandardChrome => "standard_chrome",
            KernelKind::ChromiumForTesting => "chromium_for_testing",
            KernelKind::PatchedChromium => "patched_chromium",
        }
    }

    fn str_to_kind(s: &str) -> KernelKind {
        match s {
            "chromium_for_testing" => KernelKind::ChromiumForTesting,
            "patched_chromium" => KernelKind::PatchedChromium,
            _ => KernelKind::StandardChrome,
        }
    }

    fn row_to_profile(&self, row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<Profile>> {
        let id_str: String = row.get(0)?;
        let name: String = row.get(1)?;
        let group_name: String = row.get(2)?;
        let notes: String = row.get(3)?;
        let proxy_protocol: String = row.get(4)?;
        let proxy_host: String = row.get(5)?;
        let proxy_port: i64 = row.get(6)?;
        let proxy_username: Option<String> = row.get(7)?;
        let proxy_password_enc: Option<String> = row.get(8)?;
        let proxy_sync_geo: i64 = row.get(9)?;
        let fingerprint_json: String = row.get(10)?;
        let kernel_id: Option<String> = row.get(11)?;
        let extensions_json: String = row.get(12)?;
        let start_url: Option<String> = row.get(13)?;
        let created_at_str: String = row.get(14)?;
        let updated_at_str: String = row.get(15)?;
        let sync_version: i64 = row.get(16)?;

        Ok((|| -> Result<Profile> {
            let id = Uuid::parse_str(&id_str)
                .map_err(|e| VeilError::Storage(format!("invalid profile uuid: {e}")))?;
            let password = match proxy_password_enc {
                Some(enc) if !enc.is_empty() => Some(self.secret.decrypt_string(&enc)?),
                _ => None,
            };
            let fingerprint: FingerprintConfig =
                serde_json::from_str(&fingerprint_json).map_err(Self::map_err)?;
            let extensions: Vec<String> =
                serde_json::from_str(&extensions_json).map_err(Self::map_err)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(Self::map_err)?
                .with_timezone(&Utc);
            let updated_at = DateTime::parse_from_rfc3339(&updated_at_str)
                .map_err(Self::map_err)?
                .with_timezone(&Utc);

            Ok(Profile {
                id,
                name,
                group_name,
                notes,
                proxy: ProxyConfig {
                    protocol: Self::str_to_protocol(&proxy_protocol),
                    host: proxy_host,
                    port: proxy_port as u16,
                    username: proxy_username,
                    password,
                    sync_geo: proxy_sync_geo != 0,
                },
                fingerprint,
                kernel_id,
                extensions,
                start_url,
                created_at,
                updated_at,
                sync_version,
            })
        })())
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        let conn = self.acquire_read()?;
        let mut stmt = conn
            .prepare_cached(
                r#"
                SELECT id, name, group_name, notes,
                       proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                       fingerprint_json, kernel_id, extensions_json, start_url,
                       created_at, updated_at, sync_version
                FROM profiles
                ORDER BY updated_at DESC
                "#,
            )
            .map_err(Self::map_err)?;

        let rows = stmt
            .query_map([], |row| self.row_to_profile(row))
            .map_err(Self::map_err)?;

        let mut profiles = Vec::new();
        for item in rows {
            profiles.push(item.map_err(Self::map_err)??);
        }
        Ok(profiles)
    }

    pub fn get_profile(&self, id: Uuid) -> Result<Profile> {
        let conn = self.acquire_read()?;
        let mut stmt = conn
            .prepare_cached(
                r#"
                SELECT id, name, group_name, notes,
                       proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                       fingerprint_json, kernel_id, extensions_json, start_url,
                       created_at, updated_at, sync_version
                FROM profiles
                WHERE id = ?1
                "#,
            )
            .map_err(Self::map_err)?;

        let result = stmt
            .query_row(params![id.to_string()], |row| self.row_to_profile(row))
            .optional()
            .map_err(Self::map_err)?;

        match result {
            Some(profile_res) => profile_res,
            None => Err(VeilError::NotFound(format!("profile {id} not found"))),
        }
    }

    pub fn create_profile(&self, profile: &Profile) -> Result<Profile> {
        if profile.name.trim().is_empty() {
            return Err(VeilError::Validation("profile name cannot be empty".to_string()));
        }

        let password_enc = match &profile.proxy.password {
            Some(pw) if !pw.is_empty() => Some(self.secret.encrypt_string(pw)?),
            _ => None,
        };
        let fingerprint_json = serde_json::to_string(&profile.fingerprint).map_err(Self::map_err)?;
        let extensions_json = serde_json::to_string(&profile.extensions).map_err(Self::map_err)?;

        {
            let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
            conn.execute(
                r#"
                INSERT INTO profiles (
                    id, name, group_name, notes,
                    proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                    fingerprint_json, kernel_id, extensions_json, start_url,
                    created_at, updated_at, sync_version
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                "#,
                params![
                    profile.id.to_string(),
                    profile.name.trim(),
                    profile.group_name.trim(),
                    profile.notes,
                    Self::protocol_to_str(profile.proxy.protocol),
                    profile.proxy.host.trim(),
                    profile.proxy.port as i64,
                    profile.proxy.username,
                    password_enc,
                    if profile.proxy.sync_geo { 1 } else { 0 },
                    fingerprint_json,
                    profile.kernel_id,
                    extensions_json,
                    profile.start_url,
                    profile.created_at.to_rfc3339(),
                    profile.updated_at.to_rfc3339(),
                    profile.sync_version,
                ],
            )
            .map_err(Self::map_err)?;
        }

        self.dir_manager.ensure_profile_dirs(profile.id)?;
        self.get_profile(profile.id)
    }

    pub fn update_profile(&self, id: Uuid, patch: UpdateProfileRequest) -> Result<Profile> {
        let mut current = self.get_profile(id)?;

        if let Some(name) = patch.name {
            if name.trim().is_empty() {
                return Err(VeilError::Validation("profile name cannot be empty".to_string()));
            }
            current.name = name.trim().to_string();
        }
        if let Some(group_name) = patch.group_name {
            current.group_name = if group_name.trim().is_empty() {
                "Default".to_string()
            } else {
                group_name.trim().to_string()
            };
        }
        if let Some(notes) = patch.notes {
            current.notes = notes;
        }
        if let Some(proxy) = patch.proxy {
            current.proxy = proxy;
        }
        if let Some(fingerprint) = patch.fingerprint {
            current.fingerprint = fingerprint;
        }
        if let Some(kernel_id) = patch.kernel_id {
            current.kernel_id = kernel_id;
        }
        if let Some(extensions) = patch.extensions {
            current.extensions = extensions;
        }
        if let Some(start_url) = patch.start_url {
            current.start_url = start_url;
        }

        current.updated_at = Utc::now();
        current.sync_version += 1;

        let password_enc = match &current.proxy.password {
            Some(pw) if !pw.is_empty() => Some(self.secret.encrypt_string(pw)?),
            _ => None,
        };
        let fingerprint_json = serde_json::to_string(&current.fingerprint).map_err(Self::map_err)?;
        let extensions_json = serde_json::to_string(&current.extensions).map_err(Self::map_err)?;

        let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        conn.execute(
            r#"
            UPDATE profiles SET
                name = ?2,
                group_name = ?3,
                notes = ?4,
                proxy_protocol = ?5,
                proxy_host = ?6,
                proxy_port = ?7,
                proxy_username = ?8,
                proxy_password_enc = ?9,
                proxy_sync_geo = ?10,
                fingerprint_json = ?11,
                kernel_id = ?12,
                extensions_json = ?13,
                start_url = ?14,
                updated_at = ?15,
                sync_version = ?16
            WHERE id = ?1
            "#,
            params![
                current.id.to_string(),
                current.name,
                current.group_name,
                current.notes,
                Self::protocol_to_str(current.proxy.protocol),
                current.proxy.host.trim(),
                current.proxy.port as i64,
                current.proxy.username,
                password_enc,
                if current.proxy.sync_geo { 1 } else { 0 },
                fingerprint_json,
                current.kernel_id,
                extensions_json,
                current.start_url,
                current.updated_at.to_rfc3339(),
                current.sync_version,
            ],
        )
        .map_err(Self::map_err)?;

        drop(conn);
        self.get_profile(id)
    }

    pub fn delete_profile(&self, id: Uuid) -> Result<()> {
        let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        let affected = conn
            .execute("DELETE FROM profiles WHERE id = ?1", params![id.to_string()])
            .map_err(Self::map_err)?;
        drop(conn);

        if affected == 0 {
            return Err(VeilError::NotFound(format!("profile {id} not found")));
        }

        self.dir_manager.remove_profile_dir(id)?;
        Ok(())
    }

    pub fn list_kernels(&self) -> Result<Vec<KernelEntry>> {
        let conn = self.acquire_read()?;
        let mut stmt = conn
            .prepare_cached(
                r#"
                SELECT id, name, executable_path, version, kind, is_default, created_at
                FROM kernels
                ORDER BY is_default DESC, created_at ASC
                "#,
            )
            .map_err(Self::map_err)?;

        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let name: String = row.get(1)?;
                let executable_path: String = row.get(2)?;
                let version: String = row.get(3)?;
                let kind_str: String = row.get(4)?;
                let is_default: i64 = row.get(5)?;
                let created_at_str: String = row.get(6)?;
                Ok((
                    id,
                    name,
                    executable_path,
                    version,
                    kind_str,
                    is_default,
                    created_at_str,
                ))
            })
            .map_err(Self::map_err)?;

        let mut list = Vec::new();
        for item in rows {
            let (id, name, executable_path, version, kind_str, is_default, created_at_str) =
                item.map_err(Self::map_err)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(Self::map_err)?
                .with_timezone(&Utc);
            list.push(KernelEntry {
                id,
                name,
                executable_path,
                version,
                kind: Self::str_to_kind(&kind_str),
                is_default: is_default != 0,
                created_at,
            });
        }
        Ok(list)
    }

    pub fn upsert_kernel(&self, kernel: &KernelEntry) -> Result<KernelEntry> {
        let mut conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        let tx = conn.transaction().map_err(Self::map_err)?;

        if kernel.is_default {
            tx.execute("UPDATE kernels SET is_default = 0", [])
                .map_err(Self::map_err)?;
        }

        tx.execute(
            r#"
            INSERT INTO kernels (id, name, executable_path, version, kind, is_default, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT(executable_path) DO UPDATE SET
                name = excluded.name,
                version = excluded.version,
                kind = excluded.kind,
                is_default = CASE WHEN excluded.is_default = 1 THEN 1 ELSE kernels.is_default END
            "#,
            params![
                kernel.id,
                kernel.name,
                kernel.executable_path,
                kernel.version,
                Self::kind_to_str(kernel.kind),
                if kernel.is_default { 1 } else { 0 },
                kernel.created_at.to_rfc3339(),
            ],
        )
        .map_err(Self::map_err)?;

        tx.commit().map_err(Self::map_err)?;
        drop(conn);

        self.list_kernels()?
            .into_iter()
            .find(|k| k.executable_path == kernel.executable_path)
            .ok_or_else(|| VeilError::Storage("failed to reload upserted kernel".to_string()))
    }

    pub fn set_default_kernel(&self, id: &str) -> Result<()> {
        let mut conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        let tx = conn.transaction().map_err(Self::map_err)?;
        tx.execute("UPDATE kernels SET is_default = 0", [])
            .map_err(Self::map_err)?;
        let affected = tx
            .execute("UPDATE kernels SET is_default = 1 WHERE id = ?1", params![id])
            .map_err(Self::map_err)?;
        if affected == 0 {
            return Err(VeilError::NotFound(format!("kernel {id} not found")));
        }
        tx.commit().map_err(Self::map_err)?;
        Ok(())
    }

    pub fn delete_kernel(&self, id: &str) -> Result<()> {
        let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        let affected = conn
            .execute("DELETE FROM kernels WHERE id = ?1", params![id])
            .map_err(Self::map_err)?;
        if affected == 0 {
            return Err(VeilError::NotFound(format!("kernel {id} not found")));
        }
        Ok(())
    }

    fn os_to_str(os: OsType) -> &'static str {
        match os {
            OsType::Windows => "windows",
            OsType::MacOS => "mac_os",
            OsType::Linux => "linux",
        }
    }

    fn str_to_os(s: &str) -> OsType {
        match s {
            "mac_os" => OsType::MacOS,
            "linux" => OsType::Linux,
            _ => OsType::Windows,
        }
    }

    fn webrtc_to_str(mode: WebRtcMode) -> &'static str {
        match mode {
            WebRtcMode::Disabled => "disabled",
            WebRtcMode::Altered => "altered",
            WebRtcMode::Real => "real",
        }
    }

    fn str_to_webrtc(s: &str) -> WebRtcMode {
        match s {
            "altered" => WebRtcMode::Altered,
            "real" => WebRtcMode::Real,
            _ => WebRtcMode::Disabled,
        }
    }

    fn noise_to_str(mode: NoiseMode) -> &'static str {
        match mode {
            NoiseMode::Noise => "noise",
            NoiseMode::Off => "off",
        }
    }

    fn str_to_noise(s: &str) -> NoiseMode {
        match s {
            "off" => NoiseMode::Off,
            _ => NoiseMode::Noise,
        }
    }

    fn row_to_template(&self, row: &rusqlite::Row<'_>) -> rusqlite::Result<Result<ProfileTemplate>> {
        let id: String = row.get(0)?;
        let name: String = row.get(1)?;
        let description: String = row.get(2)?;
        let group_name: String = row.get(3)?;
        let os_str: String = row.get(4)?;
        let timezone: String = row.get(5)?;
        let languages_json: String = row.get(6)?;
        let webrtc_str: String = row.get(7)?;
        let canvas_str: String = row.get(8)?;
        let audio_str: String = row.get(9)?;
        let rects_str: String = row.get(10)?;
        let proxy_protocol: String = row.get(11)?;
        let proxy_host: String = row.get(12)?;
        let proxy_port: i64 = row.get(13)?;
        let proxy_username: Option<String> = row.get(14)?;
        let proxy_password_enc: Option<String> = row.get(15)?;
        let proxy_sync_geo: i64 = row.get(16)?;
        let kernel_id: Option<String> = row.get(17)?;
        let start_url: Option<String> = row.get(18)?;
        let created_at_str: String = row.get(19)?;
        let updated_at_str: String = row.get(20)?;

        Ok((|| -> Result<ProfileTemplate> {
            let password = match proxy_password_enc {
                Some(enc) if !enc.is_empty() => Some(self.secret.decrypt_string(&enc)?),
                _ => None,
            };
            let languages: Vec<String> =
                serde_json::from_str(&languages_json).map_err(Self::map_err)?;
            let created_at = DateTime::parse_from_rfc3339(&created_at_str)
                .map_err(Self::map_err)?
                .with_timezone(&Utc);
            let updated_at = DateTime::parse_from_rfc3339(&updated_at_str)
                .map_err(Self::map_err)?
                .with_timezone(&Utc);

            Ok(ProfileTemplate {
                id,
                name,
                description,
                is_builtin: false,
                group_name,
                os: Self::str_to_os(&os_str),
                timezone,
                languages,
                webrtc_mode: Self::str_to_webrtc(&webrtc_str),
                canvas_mode: Self::str_to_noise(&canvas_str),
                audio_mode: Self::str_to_noise(&audio_str),
                client_rects_mode: Self::str_to_noise(&rects_str),
                proxy: ProxyConfig {
                    protocol: Self::str_to_protocol(&proxy_protocol),
                    host: proxy_host,
                    port: proxy_port as u16,
                    username: proxy_username,
                    password,
                    sync_geo: proxy_sync_geo != 0,
                },
                kernel_id,
                start_url,
                created_at,
                updated_at,
            })
        })())
    }

    pub fn list_custom_templates(&self) -> Result<Vec<ProfileTemplate>> {
        let conn = self.acquire_read()?;
        let mut stmt = conn
            .prepare_cached(
                r#"
                SELECT id, name, description, group_name, os, timezone, languages_json,
                       webrtc_mode, canvas_mode, audio_mode, client_rects_mode,
                       proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                       kernel_id, start_url, created_at, updated_at
                FROM templates
                ORDER BY updated_at DESC
                "#,
            )
            .map_err(Self::map_err)?;

        let rows = stmt
            .query_map([], |row| self.row_to_template(row))
            .map_err(Self::map_err)?;

        let mut list = Vec::new();
        for item in rows {
            list.push(item.map_err(Self::map_err)??);
        }
        Ok(list)
    }

    pub fn get_custom_template(&self, id: &str) -> Result<ProfileTemplate> {
        let conn = self.acquire_read()?;
        let mut stmt = conn
            .prepare_cached(
                r#"
                SELECT id, name, description, group_name, os, timezone, languages_json,
                       webrtc_mode, canvas_mode, audio_mode, client_rects_mode,
                       proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                       kernel_id, start_url, created_at, updated_at
                FROM templates
                WHERE id = ?1
                "#,
            )
            .map_err(Self::map_err)?;

        let res = stmt
            .query_row(params![id], |row| self.row_to_template(row))
            .optional()
            .map_err(Self::map_err)?;

        match res {
            Some(tpl) => tpl,
            None => Err(VeilError::NotFound(format!("template {id} not found"))),
        }
    }

    pub fn create_template(&self, req: CreateTemplateRequest) -> Result<ProfileTemplate> {
        if req.name.trim().is_empty() {
            return Err(VeilError::Validation("template name cannot be empty".to_string()));
        }

        let id = format!("tpl-{}", Uuid::new_v4());
        let now = Utc::now();
        let password_enc = match &req.proxy.password {
            Some(pw) if !pw.is_empty() => Some(self.secret.encrypt_string(pw)?),
            _ => None,
        };
        let languages = if req.languages.is_empty() {
            vec!["en-US".to_string(), "en".to_string()]
        } else {
            req.languages
        };
        let languages_json = serde_json::to_string(&languages).map_err(Self::map_err)?;
        let group_name = if req.group_name.trim().is_empty() {
            "Default".to_string()
        } else {
            req.group_name.trim().to_string()
        };

        {
            let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
            conn.execute(
                r#"
                INSERT INTO templates (
                    id, name, description, group_name, os, timezone, languages_json,
                    webrtc_mode, canvas_mode, audio_mode, client_rects_mode,
                    proxy_protocol, proxy_host, proxy_port, proxy_username, proxy_password_enc, proxy_sync_geo,
                    kernel_id, start_url, created_at, updated_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
                "#,
                params![
                    id,
                    req.name.trim(),
                    req.description.trim(),
                    group_name,
                    Self::os_to_str(req.os),
                    req.timezone.trim(),
                    languages_json,
                    Self::webrtc_to_str(req.webrtc_mode),
                    Self::noise_to_str(req.canvas_mode),
                    Self::noise_to_str(req.audio_mode),
                    Self::noise_to_str(req.client_rects_mode),
                    Self::protocol_to_str(req.proxy.protocol),
                    req.proxy.host.trim(),
                    req.proxy.port as i64,
                    req.proxy.username,
                    password_enc,
                    if req.proxy.sync_geo { 1 } else { 0 },
                    req.kernel_id,
                    req.start_url,
                    now.to_rfc3339(),
                    now.to_rfc3339(),
                ],
            )
            .map_err(Self::map_err)?;
        }

        self.get_custom_template(&id)
    }

    pub fn update_template(&self, id: &str, patch: UpdateTemplateRequest) -> Result<ProfileTemplate> {
        let mut current = self.get_custom_template(id)?;

        if let Some(name) = patch.name {
            if name.trim().is_empty() {
                return Err(VeilError::Validation("template name cannot be empty".to_string()));
            }
            current.name = name.trim().to_string();
        }
        if let Some(desc) = patch.description {
            current.description = desc.trim().to_string();
        }
        if let Some(group_name) = patch.group_name {
            current.group_name = if group_name.trim().is_empty() {
                "Default".to_string()
            } else {
                group_name.trim().to_string()
            };
        }
        if let Some(os) = patch.os {
            current.os = os;
        }
        if let Some(timezone) = patch.timezone {
            current.timezone = timezone.trim().to_string();
        }
        if let Some(languages) = patch.languages {
            if !languages.is_empty() {
                current.languages = languages;
            }
        }
        if let Some(webrtc) = patch.webrtc_mode {
            current.webrtc_mode = webrtc;
        }
        if let Some(canvas) = patch.canvas_mode {
            current.canvas_mode = canvas;
        }
        if let Some(audio) = patch.audio_mode {
            current.audio_mode = audio;
        }
        if let Some(rects) = patch.client_rects_mode {
            current.client_rects_mode = rects;
        }
        if let Some(proxy) = patch.proxy {
            current.proxy = proxy;
        }
        if let Some(kernel_id) = patch.kernel_id {
            current.kernel_id = kernel_id;
        }
        if let Some(start_url) = patch.start_url {
            current.start_url = start_url;
        }
        current.updated_at = Utc::now();

        let password_enc = match &current.proxy.password {
            Some(pw) if !pw.is_empty() => Some(self.secret.encrypt_string(pw)?),
            _ => None,
        };
        let languages_json = serde_json::to_string(&current.languages).map_err(Self::map_err)?;

        {
            let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
            conn.execute(
                r#"
                UPDATE templates SET
                    name = ?2,
                    description = ?3,
                    group_name = ?4,
                    os = ?5,
                    timezone = ?6,
                    languages_json = ?7,
                    webrtc_mode = ?8,
                    canvas_mode = ?9,
                    audio_mode = ?10,
                    client_rects_mode = ?11,
                    proxy_protocol = ?12,
                    proxy_host = ?13,
                    proxy_port = ?14,
                    proxy_username = ?15,
                    proxy_password_enc = ?16,
                    proxy_sync_geo = ?17,
                    kernel_id = ?18,
                    start_url = ?19,
                    updated_at = ?20
                WHERE id = ?1
                "#,
                params![
                    current.id,
                    current.name,
                    current.description,
                    current.group_name,
                    Self::os_to_str(current.os),
                    current.timezone,
                    languages_json,
                    Self::webrtc_to_str(current.webrtc_mode),
                    Self::noise_to_str(current.canvas_mode),
                    Self::noise_to_str(current.audio_mode),
                    Self::noise_to_str(current.client_rects_mode),
                    Self::protocol_to_str(current.proxy.protocol),
                    current.proxy.host.trim(),
                    current.proxy.port as i64,
                    current.proxy.username,
                    password_enc,
                    if current.proxy.sync_geo { 1 } else { 0 },
                    current.kernel_id,
                    current.start_url,
                    current.updated_at.to_rfc3339(),
                ],
            )
            .map_err(Self::map_err)?;
        }

        self.get_custom_template(id)
    }

    pub fn delete_template(&self, id: &str) -> Result<()> {
        let conn = self.write_conn.lock().map_err(|e| VeilError::Storage(e.to_string()))?;
        let affected = conn
            .execute("DELETE FROM templates WHERE id = ?1", params![id])
            .map_err(Self::map_err)?;
        if affected == 0 {
            return Err(VeilError::NotFound(format!("template {id} not found")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use veil_core::{CreateProfileRequest, OsType};

    #[test]
    fn profile_crud_encrypts_password_at_rest() {
        let temp_dir = std::env::temp_dir().join(format!("veil_storage_test_{}", Uuid::new_v4()));
        let storage = Storage::open(&temp_dir).expect("open storage");

        let req = CreateProfileRequest {
            name: "Shopee US-01".to_string(),
            group_name: "Ecommerce".to_string(),
            notes: "test".to_string(),
            proxy: ProxyConfig {
                protocol: ProxyProtocol::Socks5,
                host: "198.51.100.10".to_string(),
                port: 1080,
                username: Some("alice".to_string()),
                password: Some("super-secret-pass".to_string()),
                sync_geo: true,
            },
            fingerprint: None,
            os: OsType::Windows,
            seed: Some(12345),
            browser_major: Some(158),
            kernel_id: None,
            extensions: vec![],
            start_url: Some("https://example.com".to_string()),
        };

        let created = storage
            .create_profile(&req.into_profile(158))
            .expect("create profile");
        assert_eq!(created.proxy.password.as_deref(), Some("super-secret-pass"));
        assert!(temp_dir
            .join("profiles")
            .join(created.id.to_string())
            .join("user_data")
            .exists());

        // Inspect raw sqlite column to verify password is not stored in plaintext.
        {
            let conn = storage.write_conn.lock().unwrap();
            let raw_pw: Option<String> = conn
                .query_row(
                    "SELECT proxy_password_enc FROM profiles WHERE id = ?1",
                    params![created.id.to_string()],
                    |r| r.get(0),
                )
                .unwrap();
            let enc = raw_pw.unwrap();
            assert!(enc.starts_with("v1:"));
            assert!(!enc.contains("super-secret-pass"));
        }

        let updated = storage
            .update_profile(
                created.id,
                UpdateProfileRequest {
                    name: Some("Shopee US-02".to_string()),
                    ..Default::default()
                },
            )
            .expect("update profile");
        assert_eq!(updated.name, "Shopee US-02");
        assert_eq!(updated.sync_version, 2);

        storage.delete_profile(created.id).expect("delete profile");
        assert!(!temp_dir
            .join("profiles")
            .join(created.id.to_string())
            .exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn template_crud_encrypts_password_at_rest() {
        let temp_dir = std::env::temp_dir().join(format!("veil_tpl_test_{}", Uuid::new_v4()));
        let storage = Storage::open(&temp_dir).expect("open storage");

        let created = storage
            .create_template(CreateTemplateRequest {
                name: "美区定制模板".to_string(),
                description: "测试".to_string(),
                group_name: "Shop".to_string(),
                os: OsType::Windows,
                timezone: "America/Chicago".to_string(),
                languages: vec!["en-US".to_string(), "en".to_string()],
                webrtc_mode: WebRtcMode::Disabled,
                canvas_mode: NoiseMode::Noise,
                audio_mode: NoiseMode::Noise,
                client_rects_mode: NoiseMode::Noise,
                proxy: ProxyConfig {
                    protocol: ProxyProtocol::Http,
                    host: "127.0.0.1".to_string(),
                    port: 7890,
                    username: Some("u1".to_string()),
                    password: Some("tpl-secret-pw".to_string()),
                    sync_geo: true,
                },
                kernel_id: None,
                start_url: Some("https://www.amazon.com/".to_string()),
            })
            .expect("create template");

        assert_eq!(created.proxy.password.as_deref(), Some("tpl-secret-pw"));
        assert_eq!(storage.list_custom_templates().unwrap().len(), 1);

        {
            let conn = storage.write_conn.lock().unwrap();
            let raw_pw: Option<String> = conn
                .query_row(
                    "SELECT proxy_password_enc FROM templates WHERE id = ?1",
                    params![created.id],
                    |r| r.get(0),
                )
                .unwrap();
            let enc = raw_pw.unwrap();
            assert!(enc.starts_with("v1:"));
            assert!(!enc.contains("tpl-secret-pw"));
        }

        let updated = storage
            .update_template(
                &created.id,
                UpdateTemplateRequest {
                    name: Some("美区定制模板-v2".to_string()),
                    ..Default::default()
                },
            )
            .expect("update template");
        assert_eq!(updated.name, "美区定制模板-v2");

        storage.delete_template(&created.id).expect("delete template");
        assert!(storage.list_custom_templates().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn concurrent_wal_reads_do_not_block_on_single_mutex() {
        let temp_dir = std::env::temp_dir().join(format!("veil_wal_test_{}", Uuid::new_v4()));
        let storage = Storage::open(&temp_dir).expect("open storage");

        let mut ids = Vec::new();
        for i in 0..5 {
            let req = CreateProfileRequest {
                name: format!("WAL-Profile-{i}"),
                group_name: "Default".to_string(),
                notes: String::new(),
                proxy: ProxyConfig::default(),
                fingerprint: None,
                os: OsType::Windows,
                seed: Some(100 + i),
                browser_major: Some(136),
                kernel_id: None,
                extensions: vec![],
                start_url: None,
            };
            let created = storage
                .create_profile(&req.into_profile(136))
                .expect("create profile");
            ids.push(created.id);
        }

        // Hold write_conn lock explicitly while multiple reader threads query concurrently.
        let write_guard = storage.write_conn.lock().unwrap();
        let mut handles = Vec::new();
        for tid in 0..4 {
            let s = storage.clone();
            let target_id = ids[tid % ids.len()];
            handles.push(std::thread::spawn(move || {
                for _ in 0..10 {
                    let list = s.list_profiles().expect("concurrent list_profiles");
                    assert_eq!(list.len(), 5);
                    let one = s.get_profile(target_id).expect("concurrent get_profile");
                    assert_eq!(one.id, target_id);
                }
            }));
        }
        for h in handles {
            h.join().expect("reader thread succeeded");
        }
        drop(write_guard);

        // Now perform an update while readers run concurrently.
        let writer_storage = storage.clone();
        let update_id = ids[0];
        let writer = std::thread::spawn(move || {
            writer_storage
                .update_profile(
                    update_id,
                    UpdateProfileRequest {
                        name: Some("WAL-Profile-Updated".to_string()),
                        ..Default::default()
                    },
                )
                .expect("update profile");
        });
        let reader_storage = storage.clone();
        let reader = std::thread::spawn(move || {
            for _ in 0..10 {
                let list = reader_storage.list_profiles().expect("list during write");
                assert_eq!(list.len(), 5);
            }
        });
        writer.join().expect("writer succeeded");
        reader.join().expect("reader succeeded");

        let updated = storage.get_profile(ids[0]).expect("get updated");
        assert_eq!(updated.name, "WAL-Profile-Updated");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
