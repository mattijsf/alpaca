// SPDX-License-Identifier: GPL-3.0-or-later

//! Local-first SQLite persistence for mobile settings and added music sources.

use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::vm::SettingsVm;
use crate::MobileError;

/// SQLite-backed key-value and source-list store (`mobile-state.db`).
pub(crate) struct MobileStore {
    conn: Connection,
}

impl MobileStore {
    /// Opens or creates the mobile state database at `path` (or in-memory if `None`).
    pub(crate) fn open(path: Option<&Path>) -> Result<Self, MobileError> {
        let conn = match path {
            Some(p) => {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| MobileError::Storage(e.to_string()))?;
                }
                Connection::open(p).map_err(|e| MobileError::Storage(e.to_string()))?
            }
            None => {
                Connection::open_in_memory().map_err(|e| MobileError::Storage(e.to_string()))?
            }
        };
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS mobile_kv (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mobile_sources (
                id TEXT PRIMARY KEY,
                added_order INTEGER NOT NULL
            );",
        )
        .map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(Self { conn })
    }

    /// Reads all added built-in source ids in the order they were added.
    pub(crate) fn added_sources(&self) -> Result<Vec<String>, MobileError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM mobile_sources ORDER BY added_order ASC")
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| MobileError::Storage(e.to_string()))
    }

    /// Persists a newly added built-in source id.
    pub(crate) fn add_source(&self, id: &str) -> Result<(), MobileError> {
        let next_order: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(added_order), 0) + 1 FROM mobile_sources",
                [],
                |row| row.get(0),
            )
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        self.conn
            .execute(
                "INSERT OR IGNORE INTO mobile_sources (id, added_order) VALUES (?1, ?2)",
                params![id, next_order],
            )
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Removes an added built-in source id.
    pub(crate) fn remove_source(&self, id: &str) -> Result<(), MobileError> {
        self.conn
            .execute("DELETE FROM mobile_sources WHERE id = ?1", params![id])
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Reads one setting value by key.
    pub(crate) fn get(&self, key: &str) -> Result<Option<String>, MobileError> {
        self.conn
            .query_row(
                "SELECT value FROM mobile_kv WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| MobileError::Storage(e.to_string()))
    }

    /// Persists one setting value by key.
    pub(crate) fn set(&self, key: &str, value: &str) -> Result<(), MobileError> {
        self.conn
            .execute(
                "INSERT INTO mobile_kv (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| MobileError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Loads the full [`SettingsVm`], applying defaults for any unset keys.
    pub(crate) fn load_settings(&self) -> Result<SettingsVm, MobileError> {
        let mut settings = SettingsVm::default();
        if let Some(v) = self.get("core_library")? {
            settings.core_library = v != "false";
        }
        if let Some(v) = self.get("album_order")? {
            settings.album_order = v;
        }
        if let Some(v) = self.get("shuffle")? {
            settings.shuffle = v == "true";
        }
        if let Some(v) = self.get("repeat")? {
            settings.repeat = v;
        }
        if let Some(v) = self.get("locale")? {
            let trimmed = v.trim();
            settings.locale = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("system") {
                "system".into()
            } else {
                alpaca_i18n::Locale::from_tag(trimmed).code().into()
            };
        }
        Ok(settings)
    }
}
