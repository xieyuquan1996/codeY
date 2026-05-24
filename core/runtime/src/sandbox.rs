use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SandboxPolicy {
    pub allowed_programs: Vec<PathBuf>,
    pub allowed_cwd: Vec<PathBuf>,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub env_allowlist: Vec<String>,
}

impl SandboxPolicy {
    pub fn restrictive_default(cwd: PathBuf) -> Self {
        Self {
            allowed_programs: Vec::new(),
            allowed_cwd: vec![cwd],
            timeout: Duration::from_secs(30),
            max_output_bytes: 1024 * 1024,
            env_allowlist: vec!["PATH".to_string()],
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::SandboxPolicy;

    #[test]
    fn restrictive_default_sets_conservative_limits() {
        let cwd = std::path::PathBuf::from("/tmp");

        let policy = SandboxPolicy::restrictive_default(cwd.clone());

        assert!(policy.allowed_programs.is_empty());
        assert_eq!(policy.allowed_cwd, vec![cwd]);
        assert!(policy.timeout >= Duration::from_secs(1));
        assert!(policy.max_output_bytes >= 1024);
        assert!(policy.env_allowlist.iter().any(|name| name == "PATH"));
    }
}
