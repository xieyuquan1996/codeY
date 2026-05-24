use std::path::{Path, PathBuf};

use crate::ToolError;

pub fn check_allowed(path: &Path, allowed_roots: &[PathBuf]) -> Result<PathBuf, ToolError> {
    let canon = path.canonicalize()?;
    check_canonical_allowed(&canon, allowed_roots)?;
    Ok(canon)
}

pub fn check_canonical_allowed(path: &Path, allowed_roots: &[PathBuf]) -> Result<(), ToolError> {
    for root in allowed_roots {
        let root_canon = root.canonicalize()?;
        if path.starts_with(&root_canon) {
            return Ok(());
        }
    }
    Err(ToolError::PathNotAllowed(path.display().to_string()))
}
