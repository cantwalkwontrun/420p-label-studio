//! Recent label paths are stored locally and never uploaded.
use std::{fs, io, path::{Path, PathBuf}};

const MAX_BYTES: usize = 64 * 1024;
const MAX_ENTRIES: usize = 10;
const MAX_PATH_BYTES: usize = 32768;

fn location() -> Option<PathBuf> {
    #[cfg(test)] { std::env::var_os("DYMO_TEST_RECENTS_DIR").map(|p| PathBuf::from(p).join("recent-labels.json"))}
    #[cfg(not(test))] { Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("420P Label Studio").join("recent-labels.json")) }
}

pub fn load() -> Vec<PathBuf> {
    let Some(path) = location() else { return Vec::new() };
    let Ok(data) = crate::project_io::read_bounded(&path, MAX_BYTES) else { return Vec::new() };
    serde_json::from_slice::<Vec<String>>(&data)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.is_empty() && p.len() <= MAX_PATH_BYTES)
        .take(MAX_ENTRIES)
        .map(PathBuf::from)
        .collect()
}

fn updated_history(mut entries: Vec<PathBuf>, path: &Path) -> Option<Vec<u8>> {
    let text = path.to_str()?;
    if text.is_empty() || text.len() > MAX_PATH_BYTES {
        return None;
    }
    let key = text.to_lowercase();
    entries.retain(|p| p.to_string_lossy().to_lowercase() != key);
    entries.insert(0, path.to_owned());
    entries.truncate(MAX_ENTRIES);
    // Escaping Windows separators can make the JSON larger than the paths.
    while !entries.is_empty() {
        let bytes = serde_json::to_vec(&entries).ok()?;
        if bytes.len() <= MAX_BYTES {
            return Some(bytes);
        }
        entries.pop();
    }
    None
}

pub fn record(path: &Path) {
    if !path.is_absolute() || !path.is_file() { return; }
    let Some(store) = location() else { return };
    let Some(parent) = store.parent() else { return };
    if fs::create_dir_all(parent).is_err() { return; }
    if let Some(bytes) = updated_history(load(), path) {
        let _ = crate::project_io::write_project(&store, &bytes, store.is_file());
    }
}

pub fn clear() -> io::Result<()> {
    let path = location().ok_or_else(|| io::Error::other("Recent label storage is unavailable."))?;
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_histories_preserve_the_newest_paths_within_the_read_limit() {
        let entries = (0..10)
            .map(|n| PathBuf::from(format!("{}{n}.420p", "x".repeat(15_000))))
            .collect();
        let bytes = updated_history(entries, Path::new("new.420p")).unwrap();
        assert!(bytes.len() <= MAX_BYTES);
        let saved: Vec<String> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved.len(), 5);
        assert_eq!(saved[0], "new.420p");
        assert!(saved[4].ends_with("3.420p"));
    }

    #[test]
    fn recent_history_moves_a_case_insensitive_match_to_the_front() {
        let entries = vec!["other.420p".into(), "label.420p".into()];
        let bytes = updated_history(entries, Path::new("LABEL.420p")).unwrap();
        let saved: Vec<String> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(saved, ["LABEL.420p", "other.420p"]);
    }
}
