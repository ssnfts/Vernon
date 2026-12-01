use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Resolve existing ancestors too, so an output through a directory link
/// cannot bypass protection just because its final component does not exist.
fn identity(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| e.to_string())?;
    let mut parent = absolute.as_path();
    let mut suffix = Vec::new();
    loop {
        match fs::canonicalize(parent) {
            Ok(mut canonical) => {
                for name in suffix.iter().rev() {
                    canonical.push(name);
                }
                let mut normalized = PathBuf::new();
                for component in canonical.components() {
                    match component {
                        Component::CurDir => {}
                        Component::ParentDir => {
                            normalized.pop();
                        }
                        other => normalized.push(other.as_os_str()),
                    }
                }
                canonical = normalized;
                #[cfg(windows)]
                {
                    canonical = PathBuf::from(canonical.to_string_lossy().to_lowercase());
                }
                return Ok(canonical);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                suffix.push(
                    parent
                        .file_name()
                        .ok_or_else(|| format!("cannot resolve {}", path.display()))?
                        .to_os_string(),
                );
                parent = parent
                    .parent()
                    .ok_or_else(|| format!("cannot resolve {}", path.display()))?;
            }
            Err(e) => return Err(format!("cannot verify path {}: {e}", path.display())),
        }
    }
}

fn same_bytes(a: &Path, b: &Path) -> Result<bool, String> {
    let mut a = fs::File::open(a).map_err(|e| e.to_string())?;
    let mut b = fs::File::open(b).map_err(|e| e.to_string())?;
    let mut ab = [0_u8; 16 * 1024];
    let mut bb = [0_u8; 16 * 1024];
    loop {
        let n = a.read(&mut ab).map_err(|e| e.to_string())?;
        b.read_exact(&mut bb[..n]).map_err(|e| e.to_string())?;
        if ab[..n] != bb[..n] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(true);
        }
    }
}

/// Minimal pre-write guard. Existing hard links are conservatively covered
/// by byte comparison (so identical independent copies are protected too).
/// This is not a filesystem sandbox: it cannot close a concurrent rename or
/// link replacement race, or discover sources absent from the graph.
pub fn reject_source_alias(output: &Path, sources: &[PathBuf]) -> Result<(), String> {
    let output_id = identity(output)?;
    for source in sources {
        let source_id = identity(source)?;
        if output_id == source_id
            || output_id.starts_with(&source_id)
            || source_id.starts_with(&output_id)
        {
            return Err(format!(
                "output would overwrite an imported source: {}",
                source.display()
            ));
        }
        let output_meta = match fs::metadata(output) {
            Ok(metadata) => Some(metadata),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot verify output identity: {e}")),
        };
        if let (Some(a), Ok(b)) = (output_meta, fs::metadata(source)) {
            if a.is_file() && b.is_file() && a.len() == b.len() && same_bytes(output, source)? {
                return Err(format!(
                    "existing output matches imported source bytes (possible hard link): {}",
                    source.display()
                ));
            }
        }
    }
    Ok(())
}
