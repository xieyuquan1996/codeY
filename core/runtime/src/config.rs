use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct RuntimeConfig {
    pub allowed_roots: Arc<Vec<PathBuf>>,
}
