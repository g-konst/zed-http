use std::time::Instant;
use crate::parser::HttpRequest;
// Import HeaderName to easily parse dynamic string header names
use attohttpc::header::HeaderName;

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub duration_ms: u64,
}

pub fn execute_request(req: &HttpRequest) -> anyhow::Result<HttpResponse> {
    use attohttpc::Method;

    let method = Method::from_bytes(req.method.as_bytes())
        .map_err(|_| anyhow::anyhow!("Unknown HTTP method: {}", req.method))?;

    // Clone headers upfront — attohttpc requires 'static lifetimes on header values.
    let headers: Vec<(String, String)> = req.headers.clone();
    let body = req.body.clone();
    let url = req.url.clone();

    let start = Instant::now();

    let response = match body {
        Some(body) => {
            let mut builder = attohttpc::RequestBuilder::new(method, &url);
            for (k, v) in &headers {
                // Parse the dynamic String into a HeaderName
                let header_name = HeaderName::from_bytes(k.as_bytes())
                    .map_err(|_| anyhow::anyhow!("Invalid header name: {}", k))?;

                builder = builder.header(header_name, v.clone());
            }
            builder.text(body).send()?
        }
        None => {
            let mut builder = attohttpc::RequestBuilder::new(method, &url);
            for (k, v) in &headers {
                // Parse the dynamic String into a HeaderName
                let header_name = HeaderName::from_bytes(k.as_bytes())
                    .map_err(|_| anyhow::anyhow!("Invalid header name: {}", k))?;

                builder = builder.header(header_name, v.clone());
            }
            builder.send()?
        }
    };

    let duration_ms = start.elapsed().as_millis() as u64;

    let status = response.status();
    let status_code = status.as_u16();
    let status_text = status.canonical_reason().unwrap_or("Unknown").to_string();

    let resp_headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("<binary>").to_string()))
        .collect();

    let resp_body = response.text()?;

    Ok(HttpResponse {
        status: status_code,
        status_text,
        headers: resp_headers,
        body: resp_body,
        duration_ms,
    })
}
