//! Persistent undo snapshot stack (`~/.local/state/rect-rs/history.json`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::{
    error::{RectError, Result},
    model::HistoryEntry,
};

/// Maximum number of undo history entries retained on disk.
pub const MAX_HISTORY_ENTRIES: usize = 20;

/// Serialized history stack file structure.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryFile {
    #[serde(default)]
    entries: Vec<HistoryEntry>,
}

/// Manages reading, pushing, and popping layout undo snapshots.
#[derive(Debug, Clone)]
pub struct HistoryStore {
    path: PathBuf,
}

impl HistoryStore {
    /// Create a history store backed by `state_dir/history.json`.
    #[must_use]
    pub fn in_state_dir(state_dir: &Path) -> Self {
        Self {
            path: state_dir.join("history.json"),
        }
    }

    /// Return the underlying history file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Push a new snapshot onto the history stack, pruning oldest entries beyond
    /// [`MAX_HISTORY_ENTRIES`].
    pub async fn push(&self, entry: HistoryEntry) -> Result<usize> {
        let mut file = self.load_file().await?;
        file.entries.push(entry);
        if file.entries.len() > MAX_HISTORY_ENTRIES {
            let drop_count = file.entries.len() - MAX_HISTORY_ENTRIES;
            file.entries.drain(0..drop_count);
        }
        let len = file.entries.len();
        self.save_file(&file).await?;
        Ok(len)
    }

    /// Peek or pop `steps` (1-based) from the top of the history stack.
    ///
    /// - `steps == 1`: returns the most recent entry (state right before the last apply).
    /// - `steps == N`: drops the newest `N - 1` entries and returns the `N`-th entry from the top.
    /// - When `commit == false` (`--dry-run`), the on-disk history is left unchanged.
    pub async fn undo(&self, steps: usize, commit: bool) -> Result<(HistoryEntry, usize)> {
        if steps == 0 {
            return Err(RectError::History("undo --steps must be >= 1".to_owned()));
        }

        let mut file = self.load_file().await?;
        if file.entries.is_empty() {
            return Err(RectError::History(
                "undo history is empty; nothing to restore".to_owned(),
            ));
        }
        if steps > file.entries.len() {
            return Err(RectError::History(format!(
                "requested undo of {steps} step(s), but only {} snapshot(s) exist in history",
                file.entries.len()
            )));
        }

        let target_idx = file.entries.len() - steps;
        let entry = file.entries[target_idx].clone();
        let remaining = target_idx;

        if commit {
            file.entries.truncate(target_idx);
            self.save_file(&file).await?;
        }

        Ok((entry, remaining))
    }

    /// Return the current number of stored snapshots.
    pub async fn len(&self) -> Result<usize> {
        Ok(self.load_file().await?.entries.len())
    }

    async fn load_file(&self) -> Result<HistoryFile> {
        if !fs::try_exists(&self.path).await? {
            return Ok(HistoryFile::default());
        }
        let raw = fs::read_to_string(&self.path).await?;
        if raw.trim().is_empty() {
            return Ok(HistoryFile::default());
        }
        serde_json::from_str(&raw).map_err(|err| {
            RectError::History(format!(
                "failed to parse undo history `{}`: {err}",
                self.path.display()
            ))
        })
    }

    async fn save_file(&self, file: &HistoryFile) -> Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).await?;
        }
        let json = serde_json::to_string_pretty(file).map_err(|err| {
            RectError::History(format!("failed to serialize undo history: {err}"))
        })?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json).await?;
        fs::rename(&tmp, &self.path).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;
    use crate::model::{Rect, WindowSnapshot};

    fn entry(label: &str) -> HistoryEntry {
        HistoryEntry {
            timestamp: Timestamp::now(),
            label: label.to_owned(),
            windows: vec![WindowSnapshot {
                window_id: 1,
                app_name: "Ghostty".to_owned(),
                bundle_id: Some("com.mitchellh.ghostty".to_owned()),
                pid: 100,
                title: "zsh".to_owned(),
                frame: Rect::new(0.0, 25.0, 800.0, 600.0),
                screen_index: 1,
            }],
        }
    }

    #[tokio::test]
    async fn test_should_cap_history_at_20_and_undo_steps() {
        let dir = tempfile::tempdir().unwrap();
        let store = HistoryStore::in_state_dir(dir.path());

        for i in 1..=25 {
            store.push(entry(&format!("step-{i}"))).await.unwrap();
        }
        assert_eq!(store.len().await.unwrap(), MAX_HISTORY_ENTRIES);

        // Dry-run undo does not mutate stack
        let (peeked, rem) = store.undo(2, false).await.unwrap();
        assert_eq!(peeked.label, "step-24");
        assert_eq!(rem, 18);
        assert_eq!(store.len().await.unwrap(), 20);

        // Committed undo pops 2 steps
        let (popped, rem2) = store.undo(2, true).await.unwrap();
        assert_eq!(popped.label, "step-24");
        assert_eq!(rem2, 18);
        assert_eq!(store.len().await.unwrap(), 18);
    }
}
