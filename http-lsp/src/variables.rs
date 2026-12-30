use std::collections::HashMap;
use std::path::Path;

use crate::parser::HttpRequest;

/// Holds variables from:
///  1. `.env` / `http-client.env.json` file in the workspace
///  2. `@varName = value` declarations in the .http file (handled by parser)
pub struct VariableStore {
    vars: HashMap<String, String>,
}

impl VariableStore {
    pub fn new() -> Self {
        Self {
            vars: HashMap::new(),
        }
    }

    /// Load (or reload) variables from a `.env` file next to the .http file.
    pub fn reload_from_dir(&mut self, dir: &Path) {
        // Try standard .env
        let env_path = dir.join(".env");
        if env_path.exists() {
            match dotenvy::from_path_iter(&env_path) {
                Ok(iter) => {
                    for item in iter {
                        if let Ok((k, v)) = item {
                            self.vars.insert(k, v);
                        }
                    }
                }
                Err(e) => {
                    eprintln!("Warning: failed to parse .env: {e}");
                }
            }
        }

        // Try http-client.env.json (JetBrains/VS Code REST Client format)
        let json_path = dir.join("http-client.env.json");
        if json_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&json_path) {
                if let Ok(obj) = serde_json::from_str::<serde_json::Value>(&content) {
                    // Use the "dev" environment if present, otherwise first key
                    let env_obj = obj
                        .get("dev")
                        .or_else(|| obj.as_object().and_then(|m| m.values().next()))
                        .and_then(|v| v.as_object());

                    if let Some(env) = env_obj {
                        for (k, v) in env {
                            if let Some(s) = v.as_str() {
                                self.vars.insert(k.clone(), s.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    /// Inject variables declared inside the .http file (`@name = value`).
    pub fn inject_from_file(&mut self, declared: &HashMap<String, String>) {
        for (k, v) in declared {
            self.vars.insert(k.clone(), v.clone());
        }
    }

    /// Replace all `{{varName}}` occurrences in a request's url, headers, and body.
    pub fn substitute(&self, req: &mut HttpRequest) {
        req.url = self.replace(&req.url);
        for (_, v) in req.headers.iter_mut() {
            *v = self.replace(v);
        }
        if let Some(body) = &req.body {
            req.body = Some(self.replace(body));
        }
    }

    fn replace(&self, s: &str) -> String {
        self.replace_nested(s, 0)
    }

    /// Values may refer to other variables; the depth limit guards against cycles.
    fn replace_nested(&self, s: &str, depth: usize) -> String {
        const MAX_DEPTH: usize = 10;

        let mut result = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(start) = rest.find("{{") {
            let Some(len) = rest[start + 2..].find("}}") else {
                break;
            };
            let end = start + 2 + len + 2;
            result.push_str(&rest[..start]);
            match self.vars.get(rest[start + 2..end - 2].trim()) {
                Some(value) if depth < MAX_DEPTH => {
                    result.push_str(&self.replace_nested(value, depth + 1));
                }
                // Leave unknown variables as they are
                _ => result.push_str(&rest[start..end]),
            }
            rest = &rest[end..];
        }
        result.push_str(rest);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(vars: &[(&str, &str)]) -> VariableStore {
        let vars = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        VariableStore { vars }
    }

    #[test]
    fn substitutes_nested_and_spaced_variables() {
        let vars = store(&[("host", "a.com"), ("base", "https://{{host}}/v1")]);
        assert_eq!(vars.replace("{{ base }}/x?q={{unknown}}"), "https://a.com/v1/x?q={{unknown}}");
    }

    #[test]
    fn cyclic_variables_terminate() {
        let vars = store(&[("a", "{{b}}"), ("b", "{{a}}")]);
        assert!(vars.replace("{{a}}").contains("{{"));
    }
}
