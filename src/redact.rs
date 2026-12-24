//! Keeps secrets and machine-specific paths out of anything that is persisted.
//!
//! Pruv parameters can only be `o1…` addresses, decimal integers and Booleans,
//! all of which are public contract terms. Any other value is unexpected and
//! is treated as sensitive, whatever its name.

use serde_json::Value;

const MARK: &str = "[redacted]";

#[derive(Clone, Debug, Default)]
pub struct Redactor {
    secrets: Vec<String>,
    /// Longest prefix first.
    paths: Vec<(String, &'static str)>,
}

fn public_term(value: &str) -> bool {
    let decimal =
        !value.is_empty() && value.len() <= 20 && value.bytes().all(|b| b.is_ascii_digit());
    let address = value.starts_with("o1")
        && (40..=90).contains(&value.len())
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    decimal || address
}

impl Redactor {
    pub fn path(&mut self, path: &str, label: &'static str) {
        if path.len() > 1 {
            self.paths.push((path.to_owned(), label));
            self.paths.sort_by_key(|(path, _)| std::cmp::Reverse(path.len()));
        }
    }

    /// Remember unexpected parameter values and return a safe copy.
    pub fn parameters(&mut self, value: &Value) -> Value {
        match value {
            Value::Object(map) => {
                map.iter().map(|(name, value)| (name.clone(), self.parameters(value))).collect()
            }
            Value::Array(items) => items.iter().map(|item| self.parameters(item)).collect(),
            Value::String(text) if !public_term(text) => {
                // Blanking very short strings would shred unrelated output.
                if text.len() >= 6 {
                    self.secrets.push(text.clone());
                    // A secret containing another must be replaced first.
                    self.secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
                }
                Value::String(MARK.into())
            }
            other => other.clone(),
        }
    }

    pub fn text(&self, input: &str) -> String {
        let mut text = input.to_owned();
        for secret in &self.secrets {
            text = text.replace(secret.as_str(), MARK);
        }
        for (path, label) in &self.paths {
            text = text.replace(path.as_str(), label);
        }
        bearer(&text)
    }
}

fn bearer(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find("bearer ") {
        let start = at + found + "bearer ".len();
        let end = text[start..]
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .map_or(text.len(), |offset| start + offset);
        out.push_str(&text[at..start]);
        out.push_str(MARK);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unexpected_values_vanish_and_public_terms_stay() {
        let address = "o1qyqszqgpqyqszqgpqyqszqgpqyqszqgpqyqszqgpqyqszqgpqyqs8ldvsz";
        let secret = "ab".repeat(32);
        let mut redactor = Redactor::default();
        let safe = redactor.parameters(&json!({
            "spending_key": address, "budget": "10000000", "open": true, "oops": secret,
        }));
        assert_eq!(safe["spending_key"], address);
        assert_eq!(safe["budget"], "10000000");
        assert_eq!(safe["oops"], MARK);
        assert_eq!(redactor.text(&format!("bad value {secret}!")), format!("bad value {MARK}!"));
    }

    #[test]
    fn bearer_tokens_and_paths_are_removed() {
        let mut redactor = Redactor::default();
        redactor.path("/home/me", "~");
        redactor.path("/home/me/work", "<workspace>");
        assert_eq!(
            redactor.text("authorization: Bearer abc123\n/home/me/work/a /home/me/b é"),
            format!("authorization: Bearer {MARK}\n<workspace>/a ~/b é")
        );
    }
}
