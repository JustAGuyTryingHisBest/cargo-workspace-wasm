//! The resolver's only window onto the filesystem.
//!
//! Natively this is `std::fs`. Under `builtins.wasm` there is no filesystem:
//! files are reached through Nix path values registered as roots, and
//! directories are listed with `builtins.readDir`.

use std::path::Path;

/// One entry of a directory listing.
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_file: bool,
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use super::DirEntry;
    use std::path::Path;

    pub fn read_to_string(path: &Path) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| e.to_string())
    }

    pub fn is_file(path: &Path) -> bool {
        path.is_file()
    }

    pub fn read_dir(path: &Path) -> Vec<DirEntry> {
        std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| {
                let entry_path = entry.path();
                DirEntry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    is_dir: entry_path.is_dir(),
                    is_file: entry_path.is_file(),
                }
            })
            .collect()
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use super::DirEntry;
    use nix_wasm_rust::{Type, Value};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    #[derive(Default)]
    struct NixTrees {
        /// `builtins.readDir`.
        read_dir: Option<Value>,
        /// Source trees the resolver may read, by the path they are known as.
        roots: Vec<(PathBuf, Value)>,
        /// `None` for a path that is not a directory.
        listings: HashMap<PathBuf, Option<Rc<Vec<DirEntry>>>>,
    }

    thread_local! {
        static NIX_TREES: RefCell<NixTrees> = RefCell::default();
    }

    pub fn set_read_dir(read_dir: Value) {
        NIX_TREES.with_borrow_mut(|trees| trees.read_dir = Some(read_dir));
    }

    pub fn register_root(root: PathBuf, tree: Value) {
        NIX_TREES.with_borrow_mut(|trees| trees.roots.push((root, tree)));
    }

    /// The Nix value for `path`, if it lies under a registered root.
    fn nix_value(path: &Path) -> Option<Value> {
        NIX_TREES.with_borrow(|trees| {
            let (root, tree) = trees
                .roots
                .iter()
                .filter(|(root, _)| path.starts_with(root))
                .max_by_key(|(root, _)| root.as_os_str().len())?;
            let relative = path.strip_prefix(root).ok()?.to_str()?;
            Some(if relative.is_empty() {
                *tree
            } else if matches!(tree.get_type(), Type::Path) {
                tree.make_path(relative)
            } else {
                // Fetched trees are store-path strings, which `make_path`
                // rejects; a plain string works once the root itself has
                // been read (listing the root realises its context).
                Value::make_string(path.to_str()?)
            })
        })
    }

    fn is_root(path: &Path) -> bool {
        NIX_TREES.with_borrow(|trees| trees.roots.iter().any(|(root, _)| root == path))
    }

    fn entry_of(path: &Path) -> Option<DirEntry> {
        let name = path.file_name()?.to_str()?;
        listing(path.parent()?)?
            .iter()
            .find(|entry| entry.name == name)
            .cloned()
    }

    fn is_dir(path: &Path) -> bool {
        is_root(path) || entry_of(path).is_some_and(|entry| entry.is_dir)
    }

    /// The contents of `path`, or `None` if it is not a readable directory.
    /// Checks each ancestor first because `readDir` on a missing path aborts
    /// evaluation instead of returning an error.
    fn listing(path: &Path) -> Option<Rc<Vec<DirEntry>>> {
        if let Some(cached) = NIX_TREES.with_borrow(|trees| trees.listings.get(path).cloned()) {
            return cached;
        }
        let entries = is_dir(path)
            .then(|| nix_value(path))
            .flatten()
            .map(|directory| {
                let read_dir = NIX_TREES
                    .with_borrow(|trees| trees.read_dir)
                    .expect("vfs::set_read_dir must be called before reading");
                let entries = read_dir
                    .call(&[directory])
                    .get_attrset()
                    .iter()
                    .map(|(name, file_type)| {
                        let file_type = file_type.get_string();
                        DirEntry {
                            name: name.to_string(),
                            is_dir: file_type == "directory",
                            // shortcut: symlinks are assumed to point at files,
                            // upgrade to builtins.readFileType if a workspace
                            // symlinks crate directories.
                            is_file: file_type == "regular" || file_type == "symlink",
                        }
                    })
                    .collect();
                Rc::new(entries)
            });
        NIX_TREES
            .with_borrow_mut(|trees| trees.listings.insert(path.to_path_buf(), entries.clone()));
        entries
    }

    pub fn read_to_string(path: &Path) -> Result<String, String> {
        if !is_file(path) {
            return Err("No such file".to_string());
        }
        let file = nix_value(path).ok_or("No such file")?;
        String::from_utf8(file.read_file()).map_err(|e| e.to_string())
    }

    pub fn is_file(path: &Path) -> bool {
        entry_of(path).is_some_and(|entry| entry.is_file)
    }

    pub fn read_dir(path: &Path) -> Vec<DirEntry> {
        listing(path)
            .map(|entries| entries.to_vec())
            .unwrap_or_default()
    }
}

#[cfg(target_arch = "wasm32")]
pub use backend::{register_root, set_read_dir};

/// Read a UTF-8 file; the error is the bare reason, without the path.
pub fn read_to_string(path: &Path) -> Result<String, String> {
    backend::read_to_string(path)
}

/// Whether `path` is a regular file (following symlinks natively).
pub fn is_file(path: &Path) -> bool {
    backend::is_file(path)
}

/// List a directory; empty if `path` is not a readable directory.
pub fn read_dir(path: &Path) -> Vec<DirEntry> {
    backend::read_dir(path)
}
