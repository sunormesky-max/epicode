//! 写入校验与簇分裂条件。认证和限流在 bin/cloud 里 (auth.rs), 这里只管
//! 内容边界; 宪法 (constitution.rs) 的数值规则由这里落地。

use serde::{Deserialize, Serialize};

const MAX_CONTENT_LENGTH: usize = 100000;
const MAX_QUERY_LENGTH: usize = 2000;
const MAX_LABELS_PER_MEMORY: usize = 10;
const MAX_LABEL_LENGTH: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub max_content_length: usize,
    pub max_query_length: usize,
    pub max_labels: usize,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            max_content_length: MAX_CONTENT_LENGTH,
            max_query_length: MAX_QUERY_LENGTH,
            max_labels: MAX_LABELS_PER_MEMORY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityResult {
    Allowed,
    DeniedValidation,
}

pub struct SecurityGuard {
    pub config: SecurityConfig,
}

impl Default for SecurityGuard {
    fn default() -> Self {
        Self::new(SecurityConfig::default())
    }
}

impl SecurityGuard {
    pub fn new(config: SecurityConfig) -> Self {
        Self { config }
    }

    pub fn validate_content(&self, content: &str) -> Result<(), SecurityResult> {
        if content.trim().is_empty() {
            return Err(SecurityResult::DeniedValidation);
        }
        if content.len() > self.config.max_content_length {
            return Err(SecurityResult::DeniedValidation);
        }
        Ok(())
    }

    pub fn validate_query(&self, query: &str) -> Result<(), SecurityResult> {
        if query.trim().is_empty() {
            return Err(SecurityResult::DeniedValidation);
        }
        if query.len() > self.config.max_query_length {
            return Err(SecurityResult::DeniedValidation);
        }
        Ok(())
    }

    pub fn validate_labels(&self, labels: &[String]) -> Result<(), SecurityResult> {
        if labels.len() > self.config.max_labels {
            return Err(SecurityResult::DeniedValidation);
        }
        for label in labels {
            if label.len() > MAX_LABEL_LENGTH || label.trim().is_empty() {
                return Err(SecurityResult::DeniedValidation);
            }
            if !label.chars().all(|c| {
                c.is_alphanumeric()
                    || c == '-'
                    || c == '_'
                    || c == '.'
                    || c == ':'
                    || c == '/'
                    || c.is_whitespace()
            }) {
                return Err(SecurityResult::DeniedValidation);
            }
        }
        Ok(())
    }

    /// 宪法 3.4: 只有标签熵超标的中型簇, 或足够大的簇, 才允许裂变。
    pub fn fission_allowed(entropy: f64, cluster_size: usize) -> bool {
        cluster_size >= 30 || (entropy >= 0.4 && cluster_size >= 6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_guard() -> SecurityGuard {
        SecurityGuard::new(SecurityConfig {
            max_content_length: 100,
            max_query_length: 50,
            max_labels: 5,
        })
    }

    #[test]
    fn validate_content_ok() {
        let guard = test_guard();
        assert!(guard.validate_content("hello world").is_ok());
    }

    #[test]
    fn validate_content_empty() {
        let guard = test_guard();
        assert_eq!(
            guard.validate_content("").unwrap_err(),
            SecurityResult::DeniedValidation
        );
    }

    #[test]
    fn validate_content_too_long() {
        let guard = test_guard();
        let long = "x".repeat(101);
        assert_eq!(
            guard.validate_content(&long).unwrap_err(),
            SecurityResult::DeniedValidation
        );
    }

    #[test]
    fn validate_query_too_long() {
        let guard = test_guard();
        let long = "q".repeat(51);
        assert_eq!(
            guard.validate_query(&long).unwrap_err(),
            SecurityResult::DeniedValidation
        );
    }

    #[test]
    fn validate_labels_too_many() {
        let guard = test_guard();
        let labels: Vec<String> = (0..6).map(|i| format!("label{}", i)).collect();
        assert_eq!(
            guard.validate_labels(&labels).unwrap_err(),
            SecurityResult::DeniedValidation
        );
    }

    #[test]
    fn validate_labels_rejects_brackets_and_accepts_path_like_labels() {
        let guard = test_guard();
        assert_eq!(
            guard.validate_labels(&["a(b)".to_string()]).unwrap_err(),
            SecurityResult::DeniedValidation
        );
        assert!(guard.validate_labels(&["rust/async".to_string()]).is_ok());
    }

    #[test]
    fn fission_needs_high_entropy_or_a_large_cluster() {
        assert!(!SecurityGuard::fission_allowed(0.1, 5));
        assert!(!SecurityGuard::fission_allowed(0.8, 3));
        assert!(SecurityGuard::fission_allowed(0.6, 10));
        assert!(SecurityGuard::fission_allowed(0.0, 30));
    }
}
