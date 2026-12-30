mod parser;
mod executor;
mod history;
mod variables;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer, LspService, Server};

use executor::execute_request;
use history::{HistoryStore, HistoryEntry};
use parser::{parse_requests, parse_variables, HttpRequest};
use variables::VariableStore;

// ── State ─────────────────────────────────────────────────────────────────────

struct Document {
    requests: Vec<HttpRequest>,
    /// Variables declared in the file itself (`@name = value`)
    variables: HashMap<String, String>,
}

struct Backend {
    client: Client,
    /// uri → parsed document (cached after each open/change)
    documents: Arc<Mutex<HashMap<String, Document>>>,
    history: Arc<Mutex<HistoryStore>>,
}

// ── LSP implementation ────────────────────────────────────────────────────────

#[async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, _params: InitializeParams) -> Result<InitializeResult> {
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                // We want full document sync so we always have the latest text
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                // Advertise CodeLens support
                code_lens_provider: Some(CodeLensOptions {
                    resolve_provider: Some(false),
                }),
                // Advertise the custom "httpClient/runRequest" command
                execute_command_provider: Some(ExecuteCommandOptions {
                    commands: vec![
                        "httpClient/runRequest".to_string(),
                        "httpClient/showHistory".to_string(),
                    ],
                    ..Default::default()
                }),
                ..Default::default()
            },
            server_info: Some(ServerInfo {
                name: "http-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client
            .log_message(MessageType::INFO, "http-lsp server started")
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    // ── Document sync ─────────────────────────────────────────────────────────

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        let text = params.text_document.text;
        self.update_document(uri, text).await;
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let uri = params.text_document.uri.to_string();
        if let Some(change) = params.content_changes.into_iter().last() {
            self.update_document(uri, change.text).await;
        }
    }

    // ── CodeLens ──────────────────────────────────────────────────────────────

    async fn code_lens(&self, params: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        let uri = params.text_document.uri.to_string();
        let docs = self.documents.lock().await;

        let Some(document) = docs.get(&uri) else {
            return Ok(None);
        };

        let lenses: Vec<CodeLens> = document
            .requests
            .iter()
            .map(|req| {
                // The lens sits on the method line (e.g. "GET https://…")
                let range = Range {
                    start: Position {
                        line: req.line as u32,
                        character: 0,
                    },
                    end: Position {
                        line: req.line as u32,
                        character: 0,
                    },
                };

                // Arguments passed to the command handler
                let args = serde_json::json!({
                    "uri": uri,
                    "requestIndex": req.index,
                });

                CodeLens {
                    range,
                    command: Some(Command {
                        title: "▶ Run".to_string(),
                        command: "httpClient/runRequest".to_string(),
                        arguments: Some(vec![args]),
                    }),
                    data: None,
                }
            })
            .collect();

        Ok(Some(lenses))
    }

    // ── Command execution ─────────────────────────────────────────────────────

    async fn execute_command(&self, params: ExecuteCommandParams) -> Result<Option<serde_json::Value>> {
        match params.command.as_str() {
            "httpClient/runRequest" => {
                self.handle_run_request(params.arguments).await;
            }
            "httpClient/showHistory" => {
                self.handle_show_history().await;
            }
            _ => {}
        }
        Ok(None)
    }
}

// ── Backend helpers ───────────────────────────────────────────────────────────

impl Backend {
    fn new(client: Client) -> Self {
        Self {
            client,
            documents: Arc::new(Mutex::new(HashMap::new())),
            history: Arc::new(Mutex::new(HistoryStore::new())),
        }
    }

    /// Parse document text and cache its requests and variables.
    async fn update_document(&self, uri: String, text: String) {
        let document = Document {
            requests: parse_requests(&text),
            variables: parse_variables(&text),
        };
        self.documents.lock().await.insert(uri, document);
    }

    /// Execute the HTTP request at the given index and show the result.
    async fn handle_run_request(&self, args: Vec<serde_json::Value>) {
        // Extract uri + index from the command arguments
        let Some(arg) = args.first() else {
            self.show_error("httpClient/runRequest: missing arguments").await;
            return;
        };

        let uri = match arg.get("uri").and_then(|v| v.as_str()) {
            Some(u) => u.to_string(),
            None => {
                self.show_error("httpClient/runRequest: missing uri").await;
                return;
            }
        };

        let index = match arg.get("requestIndex").and_then(|v| v.as_u64()) {
            Some(i) => i as usize,
            None => {
                self.show_error("httpClient/runRequest: missing requestIndex").await;
                return;
            }
        };

        // Look up the parsed request
        let request = {
            let docs = self.documents.lock().await;
            docs.get(&uri).and_then(|doc| {
                let request = doc.requests.iter().find(|r| r.index == index)?;
                Some((request.clone(), doc.variables.clone()))
            })
        };

        let Some((mut request, file_vars)) = request else {
            self.show_error(format!("Request #{index} not found in {uri}")).await;
            return;
        };

        // Substitute variables; environment files are re-read on every run
        let mut vars = VariableStore::new();
        if let Some(dir) = Url::parse(&uri)
            .ok()
            .and_then(|u| u.to_file_path().ok())
            .as_deref()
            .and_then(|p| p.parent())
        {
            vars.reload_from_dir(dir);
        }
        vars.inject_from_file(&file_vars);
        vars.substitute(&mut request);

        // Show "running…" indicator
        self.client
            .log_message(
                MessageType::INFO,
                format!("→ {} {}", request.method, request.url),
            )
            .await;

        // Execute on a blocking thread (attohttpc is synchronous)
        let client = self.client.clone();
        let history = Arc::clone(&self.history);

        tokio::task::spawn_blocking(move || {
            let rt = tokio::runtime::Handle::current();
            match execute_request(&request) {
                Ok(response) => {
                    let entry = HistoryEntry::new(&request, &response);

                    // Store in history
                    rt.block_on(async {
                        history.lock().await.push(entry);
                    });

                    // Print formatted response to the Zed output panel
                    // (tower-lsp routes log_message → window/logMessage)
                    let output = format_response(&request, &response);
                    rt.block_on(async {
                        client.log_message(MessageType::INFO, output).await;
                    });
                }
                Err(e) => {
                    rt.block_on(async {
                        client
                            .log_message(MessageType::ERROR, format!("✗ {}", e))
                            .await;
                    });
                }
            }
        });
    }

    async fn handle_show_history(&self) {
        let history = self.history.lock().await;
        let entries = history.recent(20);

        if entries.is_empty() {
            self.client
                .log_message(MessageType::INFO, "── No request history ──")
                .await;
            return;
        }

        let mut lines = vec!["── Request History (last 20) ──".to_string()];
        for entry in entries {
            lines.push(format!(
                "[{}] {} {} → {} {}ms",
                entry.timestamp.format("%H:%M:%S"),
                entry.method,
                entry.url,
                entry.status,
                entry.duration_ms,
            ));
        }
        self.client
            .log_message(MessageType::INFO, lines.join("\n"))
            .await;
    }

    async fn show_error(&self, msg: impl Into<String>) {
        self.client
            .log_message(MessageType::ERROR, msg.into())
            .await;
    }
}

// ── Response formatter ────────────────────────────────────────────────────────

fn format_response(req: &HttpRequest, res: &executor::HttpResponse) -> String {
    let separator = "─".repeat(60);
    let mut out = vec![
        separator.clone(),
        format!("▶ {} {}", req.method, req.url),
        format!("◀ {} {}  ({} ms)", res.status, res.status_text, res.duration_ms),
        String::new(),
    ];

    if !res.headers.is_empty() {
        out.push("Headers:".to_string());
        for (k, v) in &res.headers {
            out.push(format!("  {}: {}", k, v));
        }
        out.push(String::new());
    }

    if !res.body.is_empty() {
        out.push("Body:".to_string());
        // Pretty-print JSON if possible
        let pretty = serde_json::from_str::<serde_json::Value>(&res.body)
            .ok()
            .and_then(|v| serde_json::to_string_pretty(&v).ok());
        out.push(pretty.unwrap_or_else(|| res.body.clone()));
    }

    out.push(separator);
    out.join("\n")
}

// ── CLI ───────────────────────────────────────────────────────────────────────

/// Run the request whose request line is at `line` (0-based) and print the response.
fn run_from_cli(file_path: &str, line: usize) -> anyhow::Result<()> {
    let text = std::fs::read_to_string(file_path)
        .map_err(|e| anyhow::anyhow!("failed to read {file_path}: {e}"))?;

    let mut request = parse_requests(&text)
        .into_iter()
        .find(|r| r.line == line)
        .ok_or_else(|| anyhow::anyhow!("no HTTP request found at line {}", line + 1))?;

    // Variables declared in the file override the environment files
    let mut vars = VariableStore::new();
    if let Some(dir) = std::path::Path::new(file_path).parent() {
        vars.reload_from_dir(dir);
    }
    vars.inject_from_file(&parse_variables(&text));
    vars.substitute(&mut request);

    let response = execute_request(&request)?;
    println!("{}", format_response(&request, &response));
    Ok(())
}

// ── Entry point ───────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();

    // ── CLI MODE ──────────────────────────────────────────────────────────────
    if args.len() >= 4 && args[1] == "run" {
        let file_path = &args[2];
        let line_num: usize = args[3].parse::<usize>().unwrap_or(1).saturating_sub(1);

        if let Err(e) = run_from_cli(file_path, line_num) {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
        return; // Завершаем работу, не запуская LSP
    }

    // ── LSP MODE (Ваш существующий код) ───────────────────────────────────────
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::from_default_env()
                .add_directive("http_lsp=info".parse().unwrap()),
        )
        .with_writer(std::io::stderr)
        .init();

    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();

    let (service, socket) = LspService::new(|client| Backend::new(client));
    Server::new(stdin, stdout, socket).serve(service).await;
}
