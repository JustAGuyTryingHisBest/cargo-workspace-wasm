//! Read the manifest out of a registry `.crate` archive.

use std::io::Read;
use std::path::Path;

/// Return the text of the top-level `Cargo.toml` in a `.crate` archive
/// (a gzip-compressed tarball whose entries live under `<name>-<version>/`).
///
/// That file is the manifest cargo normalized at publish time, not the
/// author's `Cargo.toml.orig`.
pub fn manifest_from_crate(crate_bytes: &[u8]) -> Result<String, String> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(crate_bytes));
    let entries = archive
        .entries()
        .map_err(|e| format!("not a readable .crate archive: {e}"))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| format!("corrupt .crate archive: {e}"))?;
        let is_top_level_manifest = entry.path().is_ok_and(|path| {
            path.components().count() == 2 && path.ends_with(Path::new("Cargo.toml"))
        });
        if is_top_level_manifest {
            let mut manifest_toml = String::new();
            entry
                .read_to_string(&mut manifest_toml)
                .map_err(|e| format!("unreadable Cargo.toml in .crate archive: {e}"))?;
            return Ok(manifest_toml);
        }
    }
    Err("no top-level Cargo.toml in .crate archive".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crate_archive(files: &[(&str, &str)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        for (path, contents) in files {
            let mut header = tar::Header::new_gnu();
            header.set_size(contents.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, path, contents.as_bytes())
                .unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn reads_top_level_manifest() {
        let archive = crate_archive(&[
            ("foo-1.0.0/vendor/bar/Cargo.toml", "nested"),
            ("foo-1.0.0/Cargo.toml.orig", "original"),
            ("foo-1.0.0/Cargo.toml", "[package]\nname = \"foo\"\n"),
        ]);
        assert_eq!(
            manifest_from_crate(&archive).unwrap(),
            "[package]\nname = \"foo\"\n"
        );
    }

    #[test]
    fn missing_manifest_errors() {
        let archive = crate_archive(&[("foo-1.0.0/src/lib.rs", "")]);
        let error = manifest_from_crate(&archive).unwrap_err();
        assert!(error.contains("no top-level Cargo.toml"), "{error}");
    }

    #[test]
    fn garbage_errors() {
        assert!(manifest_from_crate(b"not a tarball").is_err());
    }
}
