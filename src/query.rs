use serde_json::Value;

pub struct CommitSearchRepo {
    pub owner: String,
    pub repo: String,
}

/// Parsed form of a GitHub-style commit search query, approximated for Forgejo.
pub struct CommitQuery {
    pub repos: Vec<String>,
    pub orgs: Vec<String>,
    pub users: Vec<String>,
    pub authors: Vec<String>,
    pub author_names: Vec<String>,
    pub author_emails: Vec<String>,
    pub committers: Vec<String>,
    pub hashes: Vec<String>,
    pub merge: Option<bool>,
    pub terms: Vec<String>,
}

impl CommitQuery {
    pub fn parse(query: &str) -> Self {
        let mut q = CommitQuery {
            repos: Vec::new(),
            orgs: Vec::new(),
            users: Vec::new(),
            authors: Vec::new(),
            author_names: Vec::new(),
            author_emails: Vec::new(),
            committers: Vec::new(),
            hashes: Vec::new(),
            merge: None,
            terms: Vec::new(),
        };
        for tok in query.split_whitespace() {
            if let Some(v) = tok.strip_prefix("repo:") {
                q.repos.push(v.to_string());
            } else if let Some(v) = tok.strip_prefix("org:") {
                q.orgs.push(v.to_string());
            } else if let Some(v) = tok.strip_prefix("user:") {
                q.users.push(v.to_string());
            } else if let Some(v) = tok.strip_prefix("author:") {
                q.authors.push(v.to_lowercase());
            } else if let Some(v) = tok.strip_prefix("author-name:") {
                q.author_names.push(v.to_lowercase());
            } else if let Some(v) = tok.strip_prefix("author-email:") {
                q.author_emails.push(v.to_lowercase());
            } else if let Some(v) = tok.strip_prefix("committer:") {
                q.committers.push(v.to_lowercase());
            } else if let Some(v) = tok.strip_prefix("hash:") {
                q.hashes.push(v.to_lowercase());
            } else if let Some(v) = tok.strip_prefix("merge:") {
                q.merge = Some(v == "true");
            } else if tok.contains(':')
                && tok
                    .split(':')
                    .next()
                    .map(|p| {
                        [
                            "committer-name",
                            "committer-email",
                            "author-date",
                            "committer-date",
                            "is",
                            "path",
                        ]
                        .contains(&p)
                    })
                    .unwrap_or(false)
            {
                // date-range and misc qualifiers are not approximated; ignore
            } else {
                q.terms.push(tok.trim_matches('"').to_lowercase());
            }
        }
        q.terms.retain(|t| !t.is_empty());
        q
    }

    fn field_matches(c: &Value, pointer: &str, needles: &[String]) -> bool {
        needles.is_empty()
            || needles.iter().any(|n| {
                c.pointer(pointer)
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase().contains(n))
                    .unwrap_or(false)
            })
    }

    pub fn matches(&self, commit: &Value) -> bool {
        let message = commit
            .pointer("/commit/message")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_lowercase();
        if !self.terms.iter().all(|t| message.contains(t)) {
            return false;
        }
        if !self.hashes.iter().all(|h| {
            commit
                .get("sha")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_lowercase()
                .starts_with(h)
        }) {
            return false;
        }
        if !self.authors.is_empty()
            || !self.author_names.is_empty()
            || !self.author_emails.is_empty()
        {
            let author_login = commit
                .pointer("/author/login")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let author_email = commit
                .pointer("/commit/author/email")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let a_login_ok = self
                .authors
                .iter()
                .any(|a| author_login.to_lowercase() == *a || author_email.to_lowercase() == *a);
            let a_name_ok = Self::field_matches(commit, "/commit/author/name", &self.author_names);
            let a_email_ok =
                Self::field_matches(commit, "/commit/author/email", &self.author_emails);
            if !(a_login_ok || a_name_ok || a_email_ok) {
                return false;
            }
        }
        if !self.committers.is_empty() {
            let c_login = commit
                .pointer("/committer/login")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let c_email = commit
                .pointer("/commit/committer/email")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !self
                .committers
                .iter()
                .any(|c| c_login.to_lowercase() == *c || c_email.to_lowercase() == *c)
            {
                return false;
            }
        }
        if let Some(merge) = self.merge {
            let parents = commit
                .get("parents")
                .and_then(|p| p.as_array())
                .map(|a| a.len())
                .unwrap_or(0);
            if merge && parents < 2 {
                return false;
            }
            if !merge && parents >= 2 {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_qualifiers() {
        let q = CommitQuery::parse(
            "repo:acme/infra fix panic author:alice merge:true \"refactor cache\"",
        );
        assert_eq!(q.repos, vec!["acme/infra".to_string()]);
        assert_eq!(q.authors, vec!["alice".to_string()]);
        assert_eq!(q.merge, Some(true));
        assert_eq!(
            q.terms,
            vec![
                "fix".to_string(),
                "panic".to_string(),
                "refactor".to_string(),
                "cache".to_string()
            ]
        );
    }

    #[test]
    fn matches_commit() {
        let q = CommitQuery::parse("repo:a/b panic author:alice merge:true");
        let c = json!({
            "sha": "abc123",
            "commit": {"message": "fix: panic on startup", "author": {"name": "Alice", "email": "alice@x.io"}, "committer": {"name": "Alice", "email": "alice@x.io"}},
            "author": {"login": "alice"},
            "parents": [{"sha": "1"}, {"sha": "2"}]
        });
        assert!(q.matches(&c));
        let q2 = CommitQuery::parse("repo:a/b panic merge:false");
        assert!(!q2.matches(&c));
    }
}
