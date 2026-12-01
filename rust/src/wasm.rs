//! Entry point called by Nix through `builtins.wasm`.

use std::collections::HashMap;
use std::path::PathBuf;

use nix_wasm_rust::{Type, Value};

use crate::cfg_eval::TargetDescription;
use crate::crate_archive::manifest_from_crate;
use crate::lockfile_resolve::resolve_from_lockfile;
use crate::resolve::{resolve_workspace, WorkspaceResult};
use crate::vfs;

/// The plain-data part of the argument, passed as JSON so the existing
/// serde types describe it.
///
/// Two modes:
/// 1. Explicit: `metadata` + `cargoLock` (pre-generated cargo metadata JSON)
/// 2. Lockfile: neither; `Cargo.toml`/`Cargo.lock` are read from `src`
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    metadata: Option<String>,
    cargo_lock: Option<String>,
    target: TargetDescription,
    /// Features to enable on the root package.
    #[serde(default)]
    root_features: Vec<String>,
    /// Disable default features on root packages.
    #[serde(default)]
    no_default_features: bool,
    /// Allow `path = "..."` dependencies that point outside the workspace
    /// root; see `nix/lib/default.nix`.
    #[serde(default)]
    allow_external_path_deps: bool,
}

/// Resolve a cargo workspace.
///
/// `args` is an attrset:
/// - `options`: JSON string, see [`Options`]
/// - `src`: the workspace source tree (lockfile mode)
/// - `gitSources`: attrset of git checkouts keyed by `"${url}#${rev}"`
/// - `fetchCrate`: `{ name, version, checksum }: <.crate file>`
/// - `readDir`: `builtins.readDir`
///
/// Returns the resolved workspace as a JSON string.
#[no_mangle]
pub extern "C" fn resolve(args: Value) -> Value {
    match resolve_from_nix(args).and_then(|workspace| {
        serde_json::to_string(&workspace).map_err(|e| format!("failed to serialize result: {e}"))
    }) {
        Ok(workspace_json) => Value::make_string(&workspace_json),
        Err(message) => nix_wasm_rust::panic(&format!("cargo-workspace-wasm: {message}")),
    }
}

fn required_attr(args: Value, name: &str) -> Result<Value, String> {
    args.get_attr(name)
        .ok_or_else(|| format!("missing '{name}' argument"))
}

/// The path a source tree is known as; trees are path values or (for
/// fetched sources) store-path strings.
fn tree_root(tree: Value) -> Result<PathBuf, String> {
    match tree.get_type() {
        Type::Path => Ok(tree.get_path()),
        Type::String => Ok(PathBuf::from(tree.get_string())),
        _ => Err("source trees must be paths or store-path strings".to_string()),
    }
}

fn resolve_from_nix(args: Value) -> Result<WorkspaceResult, String> {
    let options: Options = serde_json::from_str(&required_attr(args, "options")?.get_string())
        .map_err(|e| format!("failed to parse options: {e}"))?;

    if let Some(metadata) = &options.metadata {
        let cargo_lock = options
            .cargo_lock
            .as_deref()
            .ok_or("'cargoLock' is required when 'metadata' is provided.")?;
        return resolve_workspace(metadata, cargo_lock, &options.target);
    }

    vfs::set_read_dir(required_attr(args, "readDir")?);

    let workspace_src = required_attr(args, "src")?;
    let workspace_root = tree_root(workspace_src)?;
    vfs::register_root(workspace_root.clone(), workspace_src);

    let mut git_sources = HashMap::new();
    if let Some(git_checkouts) = args.get_attr("gitSources") {
        for (source_key, checkout) in &git_checkouts.get_attrset() {
            let checkout_root = tree_root(checkout)?;
            vfs::register_root(checkout_root.clone(), checkout);
            git_sources.insert(source_key.to_string(), checkout_root);
        }
    }

    let lock_path = workspace_root.join("Cargo.lock");
    let cargo_lock = vfs::read_to_string(&lock_path)
        .map_err(|e| format!("Failed to read {}: {e}", lock_path.display()))?;

    let fetch_crate = required_attr(args, "fetchCrate")?;
    let fetch_crate_manifest = |name: &str, version: &str, checksum: &str| {
        let crate_file = fetch_crate.call(&[Value::make_attrset(&[
            ("name", Value::make_string(name)),
            ("version", Value::make_string(version)),
            ("checksum", Value::make_string(checksum)),
        ])]);
        manifest_from_crate(&crate_file.read_file())
    };

    resolve_from_lockfile(
        &workspace_root,
        &cargo_lock,
        &fetch_crate_manifest,
        &options.target,
        &options.root_features,
        options.no_default_features,
        &git_sources,
        options.allow_external_path_deps,
    )
}
