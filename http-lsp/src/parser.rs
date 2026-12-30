/// A parsed HTTP request from a .http file.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    /// 0-based sequential index within the file — used as a stable ID.
    pub index: usize,
    /// 0-based line number of the request-line (METHOD url HTTP/x.x).
    pub line: usize,
    /// Optional name from the preceding `### Name` separator or `# @name` comment.
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

/// Parse all HTTP requests from .http file text.
///
/// Format (VS Code REST Client compatible):
///   ### Optional request name
///   GET https://example.com/api HTTP/1.1
///   Content-Type: application/json
///   Authorization: Bearer {{token}}
///
///   { "key": "value" }
///
///   ###
///   POST …
pub fn parse_requests(text: &str) -> Vec<HttpRequest> {
    let lines: Vec<&str> = text.lines().collect();
    let mut requests = Vec::new();
    let mut i = 0;

    let mut pending_name: Option<String> = None;

    while i < lines.len() {
        let line = lines[i].trim();

        if line.starts_with("###") {
            // A `###` line starts a new section, optionally named
            let name = line.trim_start_matches('#').trim();
            pending_name = (!name.is_empty()).then(|| name.to_string());
        } else if let Some(name) = extract_at_name(line) {
            pending_name = Some(name);
        } else if let Some(req) =
            try_parse_request(&lines, &mut i, requests.len(), &mut pending_name)
        {
            // try_parse_request already moved `i` past the request
            requests.push(req);
            continue;
        }

        // Always advance, so that incomplete input can never loop forever
        i += 1;
    }

    requests
}

/// Try to parse one request starting at lines[*i].
/// Advances *i past the request body.
fn try_parse_request(
    lines: &[&str],
    i: &mut usize,
    index: usize,
    pending_name: &mut Option<String>,
) -> Option<HttpRequest> {
    if *i >= lines.len() {
        return None;
    }

    let request_line_number = *i;
    let (method, url) = parse_request_line(lines[*i])?;
    let name = pending_name.take();
    *i += 1;

    // Parse headers (key: value lines, until blank line or EOF)
    let mut headers = Vec::new();
    while *i < lines.len() {
        let l = lines[*i].trim();
        if l.is_empty() {
            *i += 1;
            break;
        }
        if l.starts_with("###") {
            break;
        }
        if let Some((k, v)) = parse_header(l) {
            headers.push((k, v));
        }
        *i += 1;
    }

    // Parse body (everything until next ### or blank line followed by non-header)
    let mut body_lines: Vec<&str> = Vec::new();
    while *i < lines.len() {
        let l = lines[*i];
        if l.trim().starts_with("###") {
            break;
        }
        body_lines.push(l);
        *i += 1;
    }

    // Trim leading/trailing blank lines from body
    while body_lines.first().map(|l| l.trim().is_empty()).unwrap_or(false) {
        body_lines.remove(0);
    }
    while body_lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        body_lines.pop();
    }

    let body = if body_lines.is_empty() {
        None
    } else {
        Some(body_lines.join("\n"))
    };

    Some(HttpRequest {
        index,
        line: request_line_number,
        name,
        method,
        url,
        headers,
        body,
    })
}

const METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT", "LIST",
];

/// Parse `METHOD url [HTTP/x.x]` → (method, url)
fn parse_request_line(line: &str) -> Option<(String, String)> {
    let (method, rest) = line.trim().split_once(char::is_whitespace)?;
    let method = method.to_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return None;
    }

    // The HTTP version is optional — we ignore it
    let rest = rest.trim();
    let url = match rest.rsplit_once(char::is_whitespace) {
        Some((url, version)) if version.starts_with("HTTP/") => url.trim_end(),
        _ => rest,
    };
    Some((method, url.to_string()))
}

fn parse_header(line: &str) -> Option<(String, String)> {
    // Skip comment lines
    if line.starts_with('#') || line.starts_with("//") {
        return None;
    }
    let idx = line.find(':')?;
    let key = line[..idx].trim().to_string();
    let val = line[idx + 1..].trim().to_string();
    Some((key, val))
}

/// Extract name from `# @name myRequestName`
fn extract_at_name(line: &str) -> Option<String> {
    let comment = line.strip_prefix('#').or_else(|| line.strip_prefix("//"))?;
    let rest = comment.trim_start().strip_prefix("@name")?;
    if !rest.starts_with(|c: char| c.is_whitespace() || c == '=') {
        return None;
    }
    let name = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=').trim_end();
    (!name.is_empty()).then(|| name.to_string())
}

pub fn parse_variables(text: &str) -> std::collections::HashMap<String, String> {
    let mut vars = std::collections::HashMap::new();
    for line in text.lines() {
        let trimmed = line.trim();

        // Ищем строки, начинающиеся с @, содержащие =
        if trimmed.starts_with('@') && trimmed.contains('=') {
            let without_at = &trimmed[1..];
            if let Some((key, val)) = without_at.split_once('=') {
                let key = key.trim().to_string();
                let val = val.trim().to_string();

                // Базовая валидация: ключ не должен быть пустым и содержать пробелы
                if !key.is_empty() && !key.contains(' ') {
                    vars.insert(key, val);
                }
            }
        }
    }
    vars
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_get() {
        let text = "GET https://example.com/api\n";
        let reqs = parse_requests(text);
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].method, "GET");
        assert_eq!(reqs[0].url, "https://example.com/api");
    }

    #[test]
    fn parses_multiple_requests() {
        let text = r#"
### First
GET https://example.com/one

### Second
POST https://example.com/two
Content-Type: application/json

{"key": "value"}
"#;
        let reqs = parse_requests(text);
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[0].name.as_deref(), Some("First"));
        assert_eq!(reqs[1].method, "POST");
        assert!(reqs[1].body.is_some());
    }

    #[test]
    fn parses_headers() {
        let text = "GET https://example.com\nAuthorization: Bearer token123\n";
        let reqs = parse_requests(text);
        assert_eq!(reqs[0].headers.len(), 1);
        assert_eq!(reqs[0].headers[0].0, "Authorization");
    }

    #[test]
    fn assigns_correct_line_numbers() {
        let text = "### req1\nGET https://a.com\n\n### req2\nPOST https://b.com\n";
        let reqs = parse_requests(text);
        assert_eq!(reqs[0].line, 1); // line 1 (0-based)
        assert_eq!(reqs[1].line, 4);
    }

    #[test]
    fn incomplete_request_line_does_not_hang() {
        assert!(parse_requests("GET").is_empty());
        assert!(parse_requests("### New\nGET \n").is_empty());
        assert!(parse_requests("GETTING started\n").is_empty());
    }

    #[test]
    fn finds_request_after_variable_declaration() {
        let text = "### A\nGET https://a.com\n\n### B\n@id = 1\n// note\nGET https://b.com/{{id}}\n";
        let reqs = parse_requests(text);
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[1].name.as_deref(), Some("B"));
        assert_eq!(reqs[1].line, 6);
    }

    #[test]
    fn at_name_comment_overrides_section_name() {
        let reqs = parse_requests("### A\n# @name login\nPOST https://a.com\n");
        assert_eq!(reqs[0].name.as_deref(), Some("login"));
    }

    #[test]
    fn strips_http_version_and_extra_spaces() {
        let reqs = parse_requests("GET   https://a.com/{{ id }}  HTTP/1.1\n");
        assert_eq!(reqs[0].url, "https://a.com/{{ id }}");
    }

    #[test]
    fn parses_variables_starting_with_name() {
        let vars = parse_variables("@name = Bob\n@namespace=x\n");
        assert_eq!(vars["name"], "Bob");
        assert_eq!(vars["namespace"], "x");
    }
}
