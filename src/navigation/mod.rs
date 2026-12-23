//! Directory navigation: per-tab history (back/forward/up) and breadcrumbs.
//!
//! The history model is fully implemented and unit-tested in Phase 1; the UI
//! wiring (address bar, back/forward buttons) arrives in Phase 2.

use std::path::{Path, PathBuf};

/// A browser-style navigation history for one tab.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct NavigationHistory {
    entries: Vec<PathBuf>,
    /// Index of the currently displayed entry inside `entries`.
    index: usize,
}

impl NavigationHistory {
    pub fn new(initial: impl Into<PathBuf>) -> Self {
        Self {
            entries: vec![initial.into()],
            index: 0,
        }
    }

    pub fn current(&self) -> &Path {
        &self.entries[self.index]
    }

    pub fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.index + 1 < self.entries.len()
    }

    /// Navigate to a new path, discarding any forward history.
    pub fn push(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        if path == self.current() {
            return;
        }
        self.entries.truncate(self.index + 1);
        self.entries.push(path);
        self.index = self.entries.len() - 1;
    }

    pub fn back(&mut self) -> bool {
        if self.can_go_back() {
            self.index -= 1;
            true
        } else {
            false
        }
    }

    pub fn forward(&mut self) -> bool {
        if self.can_go_forward() {
            self.index += 1;
            true
        } else {
            false
        }
    }

    /// Move to the parent directory. Returns `false` at a filesystem root.
    pub fn up(&mut self) -> bool {
        let Some(parent) = self.current().parent() else {
            return false;
        };
        if parent.as_os_str().is_empty() {
            return false;
        }
        self.push(parent.to_path_buf());
        true
    }
}

/// Split a path into breadcrumb segments: `["C:", "Users", "Ada"]` or
/// `["/", "home", "ada"]`.
pub fn breadcrumb_segments(path: &Path) -> Vec<String> {
    let mut segments = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::RootDir => segments.push("/".to_string()),
            std::path::Component::Prefix(prefix) => {
                segments.push(prefix.as_os_str().to_string_lossy().into_owned())
            }
            std::path::Component::Normal(part) => {
                segments.push(part.to_string_lossy().into_owned())
            }
            _ => {}
        }
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_roundtrip() {
        let mut h = NavigationHistory::new("/a");
        h.push("/a/b");
        h.push("/a/b/c");
        assert_eq!(h.current(), Path::new("/a/b/c"));
        assert!(h.back());
        assert_eq!(h.current(), Path::new("/a/b"));
        assert!(h.back());
        assert_eq!(h.current(), Path::new("/a"));
        assert!(!h.back());
        assert!(h.forward());
        assert_eq!(h.current(), Path::new("/a/b"));
    }

    #[test]
    fn pushing_new_path_clears_forward_history() {
        let mut h = NavigationHistory::new("/a");
        h.push("/a/b");
        h.push("/a/c");
        h.back();
        assert!(h.can_go_forward());
        h.push("/a/d");
        assert!(!h.can_go_forward());
        assert_eq!(h.current(), Path::new("/a/d"));
    }

    #[test]
    fn up_goes_to_parent_and_stops_at_root() {
        let mut h = NavigationHistory::new("/a/b");
        assert!(h.up());
        assert_eq!(h.current(), Path::new("/a"));
        assert!(h.up());
        assert_eq!(h.current(), Path::new("/"));
        assert!(!h.up());
    }

    #[test]
    fn breadcrumbs_split_paths() {
        assert_eq!(
            breadcrumb_segments(Path::new("/home/ada/docs")),
            vec!["/", "home", "ada", "docs"]
        );
    }
}
