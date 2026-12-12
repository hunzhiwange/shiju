use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub enum LeakResult {
    Clean,

    Detected {
        patterns: Vec<String>,

        redacted: String,
    },
}

#[derive(Debug, Clone)]
pub struct LeakDetector {
    sensitivity: f64,
}

impl Default for LeakDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl LeakDetector {
    pub fn new() -> Self {
        Self { sensitivity: 0.7 }
    }

    pub fn with_sensitivity(sensitivity: f64) -> Self {
        Self { sensitivity: sensitivity.clamp(0.0, 1.0) }
    }

    pub fn scan(&self, content: &str) -> LeakResult {
        let mut patterns = Vec::new();
        let mut redacted = content.to_string();

        self.check_api_keys(content, &mut patterns, &mut redacted);
        self.check_aws_credentials(content, &mut patterns, &mut redacted);
        self.check_generic_secrets(content, &mut patterns, &mut redacted);
        self.check_private_keys(content, &mut patterns, &mut redacted);
        self.check_jwt_tokens(content, &mut patterns, &mut redacted);
        self.check_database_urls(content, &mut patterns, &mut redacted);

        if patterns.is_empty() {
            LeakResult::Clean
        } else {
            LeakResult::Detected { patterns, redacted }
        }
    }

    fn check_api_keys(&self, content: &str, patterns: &mut Vec<String>, redacted: &mut String) {
        static API_KEY_PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
        let regexes = API_KEY_PATTERNS.get_or_init(|| {
            vec![
                (Regex::new(r"sk_(live|test)_[a-zA-Z0-9]{24,}").unwrap(), "Stripe secret key"),
                (Regex::new(r"pk_(live|test)_[a-zA-Z0-9]{24,}").unwrap(), "Stripe publishable key"),
                (
                    Regex::new(r"sk-[a-zA-Z0-9]{20,}T3BlbkFJ[a-zA-Z0-9]{20,}").unwrap(),
                    "OpenAI API key",
                ),
                (Regex::new(r"sk-[a-zA-Z0-9]{32,}").unwrap(), "OpenAI-style API key"),
                (Regex::new(r"sk-ant-[a-zA-Z0-9-_]{32,}").unwrap(), "Anthropic API key"),
                (Regex::new(r"AIza[a-zA-Z0-9_-]{35}").unwrap(), "Google API key"),
                (Regex::new(r"gh[pousr]_[a-zA-Z0-9]{36,}").unwrap(), "GitHub token"),
                (Regex::new(r"github_pat_[a-zA-Z0-9_]{22,}").unwrap(), "GitHub PAT"),
                (
                    Regex::new(r#"api[_-]?key[=:]\s*['"]*[a-zA-Z0-9_-]{20,}"#).unwrap(),
                    "Generic API key",
                ),
            ]
        });

        for (regex, name) in regexes {
            if regex.is_match(content) {
                patterns.push(name.to_string());
                *redacted = regex.replace_all(redacted, "[REDACTED_API_KEY]").to_string();
            }
        }
    }

    fn check_aws_credentials(
        &self,
        content: &str,
        patterns: &mut Vec<String>,
        redacted: &mut String,
    ) {
        static AWS_PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
        let regexes = AWS_PATTERNS.get_or_init(|| {
            vec![
                (Regex::new(r"AKIA[A-Z0-9]{16}").unwrap(), "AWS Access Key ID"),
                (
                    Regex::new(
                        r#"aws[_-]?secret[_-]?access[_-]?key[=:]\s*['"]*[a-zA-Z0-9/+=]{40}"#,
                    )
                    .unwrap(),
                    "AWS Secret Access Key",
                ),
            ]
        });

        for (regex, name) in regexes {
            if regex.is_match(content) {
                patterns.push(name.to_string());
                *redacted = regex.replace_all(redacted, "[REDACTED_AWS_CREDENTIAL]").to_string();
            }
        }
    }

    fn check_generic_secrets(
        &self,
        content: &str,
        patterns: &mut Vec<String>,
        redacted: &mut String,
    ) {
        static SECRET_PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
        let regexes = SECRET_PATTERNS.get_or_init(|| {
            vec![
                (
                    Regex::new(r#"(?i)password[=:]\s*['"]*[^\s'"]{8,}"#).unwrap(),
                    "Password in config",
                ),
                (
                    Regex::new(r#"(?i)secret[=:]\s*['"]*[a-zA-Z0-9_-]{16,}"#).unwrap(),
                    "Secret value",
                ),
                (Regex::new(r#"(?i)token[=:]\s*['"]*[a-zA-Z0-9_.-]{20,}"#).unwrap(), "Token value"),
            ]
        });

        for (regex, name) in regexes {
            if regex.is_match(content) && self.sensitivity > 0.5 {
                patterns.push(name.to_string());
                *redacted = regex.replace_all(redacted, "[REDACTED_SECRET]").to_string();
            }
        }
    }

    fn check_private_keys(&self, content: &str, patterns: &mut Vec<String>, redacted: &mut String) {
        let key_patterns = [
            ("-----BEGIN RSA PRIVATE KEY-----", "-----END RSA PRIVATE KEY-----", "RSA private key"),
            ("-----BEGIN EC PRIVATE KEY-----", "-----END EC PRIVATE KEY-----", "EC private key"),
            ("-----BEGIN PRIVATE KEY-----", "-----END PRIVATE KEY-----", "Private key"),
            (
                "-----BEGIN OPENSSH PRIVATE KEY-----",
                "-----END OPENSSH PRIVATE KEY-----",
                "OpenSSH private key",
            ),
        ];

        for (begin, end, name) in key_patterns {
            if content.contains(begin) && content.contains(end) {
                patterns.push(name.to_string());

                if let Some(start_idx) = content.find(begin)
                    && let Some(end_offset) = content[start_idx + begin.len()..].find(end)
                {
                    let end_idx = start_idx + begin.len() + end_offset + end.len();
                    let key_block = &content[start_idx..end_idx];
                    *redacted = redacted.replace(key_block, "[REDACTED_PRIVATE_KEY]");
                }
            }
        }
    }

    fn check_jwt_tokens(&self, content: &str, patterns: &mut Vec<String>, redacted: &mut String) {
        static JWT_PATTERN: OnceLock<Regex> = OnceLock::new();
        let regex = JWT_PATTERN.get_or_init(|| {
            Regex::new(r"eyJ[a-zA-Z0-9_-]*\.eyJ[a-zA-Z0-9_-]*\.[a-zA-Z0-9_-]*").unwrap()
        });

        if regex.is_match(content) {
            patterns.push("JWT token".to_string());
            *redacted = regex.replace_all(redacted, "[REDACTED_JWT]").to_string();
        }
    }

    fn check_database_urls(
        &self,
        content: &str,
        patterns: &mut Vec<String>,
        redacted: &mut String,
    ) {
        static DB_PATTERNS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
        let regexes = DB_PATTERNS.get_or_init(|| {
            vec![
                (
                    Regex::new(r"postgres(ql)?://[^:]+:[^@]+@[^\s]+").unwrap(),
                    "PostgreSQL connection URL",
                ),
                (Regex::new(r"mysql://[^:]+:[^@]+@[^\s]+").unwrap(), "MySQL connection URL"),
                (
                    Regex::new(r"mongodb(\+srv)?://[^:]+:[^@]+@[^\s]+").unwrap(),
                    "MongoDB connection URL",
                ),
                (Regex::new(r"redis://[^:]+:[^@]+@[^\s]+").unwrap(), "Redis connection URL"),
            ]
        });

        for (regex, name) in regexes {
            if regex.is_match(content) {
                patterns.push(name.to_string());
                *redacted = regex.replace_all(redacted, "[REDACTED_DATABASE_URL]").to_string();
            }
        }
    }
}

#[cfg(test)]
#[path = "leak_detector_tests.rs"]
mod leak_detector_tests;

#[cfg(test)]
#[path = "leak_detector_legacy_security_tests.rs"]
mod legacy_security_tests;
