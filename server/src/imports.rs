//! Resolving `import "name"` inside the workspace.
//!
//! In the game, a bare name is looked up along `path` in
//! ~/.config/blackdoor.conf (default `~/scripts,/mnt`), and anything under
//! `/mnt` is found at any depth. The usual way to edit scripts outside the
//! game is the `mount` command, which mirrors `/mnt` to a real folder: so a
//! workspace folder stands for `/mnt`, and `/mnt/x` paths map into it.
//! Extra folders can be added with the `blackdoor.importPaths` setting. When
//! a workspace folder holds a blackdoor.conf (or .config/blackdoor.conf), its
//! `path=` entries under `/mnt` are searched first, in their order.

use crate::analysis::ImportResolver;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MAX_FILES: usize = 20_000;
const SKIP_DIRS: &[&str] = &["node_modules", "target", "out", "dist"];

#[derive(Default, Clone)]
pub struct Index {
    /// Folders searched, in order: workspace folders first, then extra paths.
    pub roots: Vec<PathBuf>,
    /// File stem -> files, in search order.
    by_stem: HashMap<String, Vec<PathBuf>>,
    /// Folders from blackdoor.conf's `path`, mapped into the workspace.
    pub conf_dirs: Vec<PathBuf>,
}

impl Index {
    pub fn build(roots: Vec<PathBuf>) -> Index {
        let mut by_stem: HashMap<String, Vec<PathBuf>> = HashMap::new();
        let mut count = 0;
        for root in &roots {
            let mut files = Vec::new();
            walk(root, &mut files, &mut count);
            // Shallow files first: the top of /mnt before its subfolders.
            files.sort_by_key(|p| (p.components().count(), p.clone()));
            for f in files {
                if let Some(stem) = f.file_stem().and_then(|s| s.to_str()) {
                    by_stem.entry(stem.to_string()).or_default().push(f);
                }
            }
        }
        let conf_dirs = roots.iter().flat_map(|r| conf_path_dirs(r)).collect();
        Index { roots, by_stem, conf_dirs }
    }

    /// Script names for `import "..."` completion.
    pub fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.by_stem.keys().cloned().collect();
        v.sort();
        v
    }

    /// True for a script under one of the roots that the index doesn't hold
    /// (created after it was built).
    pub fn missing(&self, path: &Path) -> bool {
        path.extension().is_some_and(|e| e == "bd")
            && self.roots.iter().any(|r| path.starts_with(r))
            && !self.by_stem.values().any(|files| files.iter().any(|f| f == path))
    }

    pub fn find(&self, name: &str) -> Option<PathBuf> {
        let name = name.trim();
        if name.is_empty() || name.starts_with("~/") {
            // ~/scripts lives only in the game.
            return None;
        }
        let rel = name.strip_prefix("/mnt/").or_else(|| name.strip_prefix("mnt/")).unwrap_or(name);
        if rel.contains('/') {
            let rel = rel.trim_start_matches('/');
            for root in &self.roots {
                for candidate in [root.join(rel), root.join(format!("{rel}.bd"))] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
            return None;
        }
        let stem = rel.strip_suffix(".bd").unwrap_or(rel);
        let found = self.by_stem.get(stem)?;
        // blackdoor.conf order first, then the shallowest match.
        for dir in &self.conf_dirs {
            if let Some(f) = found.iter().find(|f| f.parent() == Some(dir.as_path())) {
                return Some(f.clone());
            }
        }
        found.first().cloned()
    }
}

/// The `/mnt` entries of `path=` in a blackdoor.conf inside `root`, mapped into `root`.
fn conf_path_dirs(root: &Path) -> Vec<PathBuf> {
    let text =
        [root.join("blackdoor.conf"), root.join(".config").join("blackdoor.conf")].iter().find_map(|f| std::fs::read_to_string(f).ok());
    let Some(text) = text else { return Vec::new() };
    parse_conf_path(&text)
        .into_iter()
        .filter_map(|entry| {
            let rest = entry.strip_prefix("/mnt")?;
            Some(root.join(rest.trim_start_matches('/')))
        })
        .collect()
}

/// The comma-separated `path=` entries of a blackdoor.conf, in order.
pub fn parse_conf_path(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("path="))
        .next_back()
        .map(|v| v.split(',').map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, count: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if *count >= MAX_FILES {
            return;
        }
        let path = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_ref()) {
                walk(&path, out, count);
            }
        } else if ft.is_file() && name.ends_with(".bd") {
            *count += 1;
            out.push(path);
        }
    }
}

/// Resolves against the index, preferring the text of open documents.
pub struct Resolver<'a> {
    pub index: &'a Index,
    pub open: &'a dyn Fn(&Path) -> Option<String>,
    /// The importing file itself, which can't import itself.
    pub current: Option<&'a Path>,
}

impl ImportResolver for Resolver<'_> {
    fn resolve(&self, name: &str) -> Option<(PathBuf, String)> {
        let path = self.index.find(name)?;
        if self.current == Some(path.as_path()) {
            return None;
        }
        let text = (self.open)(&path).or_else(|| std::fs::read_to_string(&path).ok())?;
        Some((path, text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_scripts_by_name_and_mnt_path() {
        let dir = std::env::temp_dir().join(format!("bd-imports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lib/deep")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join("lib/deep/utils.bd"), "func a():\n    pass\n").unwrap();
        std::fs::write(dir.join("utils.bd"), "").unwrap();
        std::fs::write(dir.join(".hidden/secret.bd"), "").unwrap();
        let idx = Index::build(vec![dir.clone()]);
        assert_eq!(idx.find("utils"), Some(dir.join("utils.bd")));
        assert_eq!(idx.find("utils.bd"), Some(dir.join("utils.bd")));
        assert_eq!(idx.find("/mnt/lib/deep/utils"), Some(dir.join("lib/deep/utils.bd")));
        assert_eq!(idx.find("lib/deep/utils.bd"), Some(dir.join("lib/deep/utils.bd")));
        assert_eq!(idx.find("secret"), None);
        assert_eq!(idx.find("~/scripts/utils"), None);
        assert_eq!(idx.names(), vec!["utils"]);
        assert!(!idx.missing(&dir.join("utils.bd")));
        assert!(idx.missing(&dir.join("lib/new.bd")));
        assert!(!idx.missing(&std::env::temp_dir().join("elsewhere.bd")));
        // blackdoor.conf puts /mnt/lib/deep first.
        std::fs::write(dir.join("blackdoor.conf"), "theme=hacker\npath=~/scripts,/mnt/lib/deep,/mnt\n").unwrap();
        let idx = Index::build(vec![dir.clone()]);
        assert_eq!(idx.find("utils"), Some(dir.join("lib/deep/utils.bd")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn conf_path_parsing() {
        assert_eq!(parse_conf_path("# c\npath=~/scripts, /mnt/ ,/mnt/lib\n"), vec!["~/scripts", "/mnt", "/mnt/lib"]);
        assert!(parse_conf_path("theme=x").is_empty());
    }
}
