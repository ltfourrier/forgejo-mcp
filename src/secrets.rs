use regex::Regex;
use serde_json::{Value, json};

struct Pattern {
    name: &'static str,
    re: Regex,
}

fn patterns() -> Vec<Pattern> {
    let defs: &[(&str, &str)] = &[
        ("aws-access-key-id", r"\bAKIA[0-9A-Z]{16}\b"),
        (
            "aws-secret-access-key",
            r"(?i)aws[^\n]{0,24}secret[^\n]{0,24}[0-9a-zA-Z/+]{40}\b",
        ),
        (
            "github-token",
            r"\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b|\bgithub_pat_[A-Za-z0-9_]{22,}\b",
        ),
        ("gitlab-token", r"\bglpat-[A-Za-z0-9\-_]{20,}\b"),
        ("slack-token", r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"),
        ("google-api-key", r"\bAIza[0-9A-Za-z\-_]{35}\b"),
        ("stripe-key", r"\b[sr]k_(?:live|test)_[0-9A-Za-z]{16,}\b"),
        (
            "sendgrid-api-key",
            r"\bSG\.[A-Za-z0-9_\-]{22}\.[A-Za-z0-9_\-]{43}\b",
        ),
        ("twilio-api-key", r"\bSK[0-9a-fA-F]{32}\b"),
        (
            "jwt",
            r"\beyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{5,}\b",
        ),
        (
            "private-key-block",
            r"-----BEGIN (?:RSA |EC |DSA |OPENSSH |PGP )?PRIVATE KEY(?: BLOCK)?-----",
        ),
        (
            "generic-secret-assignment",
            r#"(?i)(?:api[_-]?key|secret|password|passwd|pwd|auth[_-]?token|access[_-]?token|client[_-]?secret|private[_-]?key)\s*[:=]\s*["'][^"'\s]{8,}["']"#,
        ),
        (
            "generic-secret-assignment-bare",
            r#"(?i)(?:api[_-]?key|secret|password|passwd|auth[_-]?token|access[_-]?token|client[_-]?secret)\s*[:=]\s*[A-Za-z0-9/+_\-]{16,}\b"#,
        ),
    ];
    defs.iter()
        .map(|(name, pat)| Pattern {
            name,
            re: Regex::new(pat).expect("valid regex"),
        })
        .collect()
}

fn redact(matched: &str) -> String {
    let chars: Vec<char> = matched.chars().collect();
    if chars.len() <= 8 {
        return "***".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    format!("{prefix}…({} chars)", chars.len())
}

pub fn scan(files: &[String]) -> Value {
    let pats = patterns();
    let mut findings = Vec::new();
    for (idx, content) in files.iter().enumerate() {
        for (lineno, line) in content.lines().enumerate() {
            for p in &pats {
                for m in p.re.find_iter(line) {
                    findings.push(json!({
                        "file_index": idx,
                        "line": lineno + 1,
                        "pattern": p.name,
                        "match": redact(m.as_str()),
                    }));
                }
            }
        }
    }
    json!({
        "findings": findings,
        "scanned_files": files.len(),
        "note": "Local regex-based scan (the Forgejo API has no secret scanning endpoint). Patterns cover common token formats; matches are redacted."
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_common_secrets() {
        let files = vec![
            "aws_key = \"AKIAIOSFODNN7EXAMPLE\"\n".to_string(),
            "token = \"ghp_abcdefghijklmnopqrstuvwxyz1234567890\"\n".to_string(),
            "-----BEGIN RSA PRIVATE KEY-----\nMIIBOg==\n".to_string(),
            "password = \"hunter2hunter2\"\n".to_string(),
            "nothing here\n".to_string(),
        ];
        let out = scan(&files);
        let findings = out["findings"].as_array().unwrap();
        let names: Vec<&str> = findings
            .iter()
            .map(|f| f["pattern"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"aws-access-key-id"));
        assert!(names.contains(&"github-token"));
        assert!(names.contains(&"private-key-block"));
        assert!(names.contains(&"generic-secret-assignment"));
        assert_eq!(out["scanned_files"], 5);
        for f in findings {
            let m = f["match"].as_str().unwrap();
            assert!(!m.contains("AKIAIOSFODNN7EXAMPLE"));
        }
    }
}
