// SPDX-License-Identifier: GPL-3.0-or-later

//! An artist, an album, a folder or a genre found by its name, with the row it has in its
//! list: what a window needs to pick it again after the library was put in order anew,
//! when ids and rows are other ones.

use rusqlite::types::Value;

use crate::{Group, Index};

impl Index {
    /// The artist called `name` among those [`Index::artists`] gives of `source`, narrowed
    /// or not as they are now, and its row there; `None` when it is not among them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn artist_named(
        &self,
        source: Option<i64>,
        name: &str,
    ) -> Result<Option<(usize, Group)>, String> {
        let (of, values) = self.artists_of(source, "")?;
        let sql = format!("SELECT a.id, a.name, '', 0, {of} AND a.name = ? LIMIT ? OFFSET ?");
        self.named(&sql, &of, "a.id", (values, name.to_string()))
    }

    /// The album titled `title` by the artist called `by` among those [`Index::albums`]
    /// gives of `source` and `artist`, and its row there; `None` when it is not among
    /// them.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn album_named(
        &self,
        source: Option<i64>,
        artist: Option<i64>,
        (title, by): (&str, &str),
    ) -> Result<Option<(usize, Group)>, String> {
        let (of, mut values) = self.albums_of((source, artist), "")?;
        let sql = format!(
            "SELECT b.id, b.title, a.name, b.year, 0, {of} AND a.name = ? AND b.title = ?
             LIMIT ? OFFSET ?"
        );
        values.push(Value::Text(by.to_string()));
        let found = self.named(&sql, &of, "b.id", (values, title.to_string()))?;
        Ok(found)
    }

    /// The folder at `path` among those [`Index::folders`] gives, and its row there.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn folder_named(&self, path: &str) -> Result<Option<(usize, Group)>, String> {
        let has = "EXISTS (SELECT 1 FROM track t WHERE t.source = 0 AND t.folder = f.id)";
        let sql = format!(
            "SELECT f.id, f.path, '', 0, 0,
                    (SELECT count(*) FROM track t WHERE t.source = 0 AND t.folder = f.id)
             FROM folder f WHERE {has} AND f.path = ? LIMIT ? OFFSET ?"
        );
        let Some(group) = self
            .groups(&sql, vec![Value::Text(path.into())], 0, 1)?
            .pop()
        else {
            return Ok(None);
        };
        let before = format!("SELECT count(*) FROM folder f WHERE {has} AND f.path < ?");
        let row = self.counted(&before, vec![Value::Text(path.into())])?;
        Ok(Some((row, group)))
    }

    /// The genre called `name` among those [`Index::genres`] gives, and its row there.
    ///
    /// # Errors
    /// Says why the file could not be read.
    pub fn genre_named(&self, name: &str) -> Result<Option<(usize, Group)>, String> {
        let sql = "SELECT id, name, '', 0, 0, tracks FROM genre WHERE tracks > 0 AND name = ?
                   LIMIT ? OFFSET ?";
        let Some(group) = self
            .groups(sql, vec![Value::Text(name.into())], 0, 1)?
            .pop()
        else {
            return Ok(None);
        };
        let before = "SELECT count(*) FROM genre WHERE tracks > 0 AND id < ?";
        let row = self.counted(before, vec![Value::Integer(group.id)])?;
        Ok(Some((row, group)))
    }

    /// The one group `sql` finds when asked with `values` and then `name`, and how many
    /// of the list `of` come before it: those whose `id` is less.
    fn named(
        &self,
        sql: &str,
        of: &str,
        id: &str,
        (mut values, name): (Vec<Value>, String),
    ) -> Result<Option<(usize, Group)>, String> {
        let asked = values.len();
        values.push(Value::Text(name));
        let Some(group) = self.groups(sql, values.clone(), 0, 1)?.pop() else {
            return Ok(None);
        };
        // the list's own conditions, without the names asked for
        values.truncate(asked.min(of.matches('?').count()));
        values.push(Value::Integer(group.id));
        let before = format!("SELECT count(*) FROM (SELECT {of} AND {id} < ?)");
        Ok(Some((self.counted(&before, values)?, group)))
    }
}
