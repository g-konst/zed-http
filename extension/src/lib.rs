use zed_extension_api::{
    self as zed,
    settings::LspSettings,
    Architecture, DownloadedFileType, GithubReleaseOptions, LanguageServerId,
    LanguageServerInstallationStatus, Os, Result,
};

/// The GitHub repo that publishes http-lsp releases.
/// Releases must have assets named:
///   http-lsp-linux-x86_64.tar.gz
///   http-lsp-linux-aarch64.tar.gz
///   http-lsp-macos-x86_64.tar.gz
///   http-lsp-macos-aarch64.tar.gz
///   http-lsp-windows-x86_64.zip
const GITHUB_REPO: &str = "g-konst/zed-http";

/// File name of the binary inside the extracted archive.
const BINARY_NAME: &str = "http-lsp";

struct HttpExtension {
    /// Cached path to the downloaded binary.
    cached_binary_path: Option<String>,
}

impl HttpExtension {
    /// Return the path to the http-lsp binary.
    ///
    /// Strategy (in order):
    ///   1. Use path override from Zed settings  →  lsp."http-lsp".binary.path
    ///   2. Use `http-lsp` from the user's PATH.
    ///   3. Use a previously cached download.
    ///   4. Download latest release from GitHub.
    fn language_server_binary_path(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        // ── 1. Settings override ──────────────────────────────────────────────
        if let Ok(settings) = LspSettings::for_worktree("http-lsp", worktree) {
            if let Some(binary) = settings.binary {
                if let Some(path) = binary.path {
                    return Ok(path);
                }
            }
        }

        // ── 2. Binary installed by the user ───────────────────────────────────
        if let Some(path) = worktree.which(BINARY_NAME) {
            return Ok(path);
        }

        // ── 3. Return cached path if the binary still exists ──────────────────
        if let Some(path) = &self.cached_binary_path {
            if std::fs::metadata(path).is_ok() {
                return Ok(path.clone());
            }
        }

        // ── 4. Download from GitHub ───────────────────────────────────────────
        zed::set_language_server_installation_status(
            language_server_id,
            &LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let release = zed::latest_github_release(
            GITHUB_REPO,
            GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;

        let (os, arch) = zed::current_platform();
        let asset_name = asset_name_for(os, arch)?;

        let asset = release
            .assets
            .iter()
            .find(|a| a.name == asset_name)
            .ok_or_else(|| {
                format!(
                    "No asset '{}' found in release {}",
                    asset_name, release.version
                )
            })?;

        let version_dir = format!("http-lsp-{}", release.version);
        let binary_path = format!("{}/{}", version_dir, binary_name_for(os));

        if std::fs::metadata(&binary_path).is_err() {
            zed::set_language_server_installation_status(
                language_server_id,
                &LanguageServerInstallationStatus::Downloading,
            );

            let file_type = if matches!(os, Os::Windows) {
                DownloadedFileType::Zip
            } else {
                DownloadedFileType::GzipTar
            };

            zed::download_file(&asset.download_url, &version_dir, file_type)
                .map_err(|e| format!("Failed to download http-lsp: {e}"))?;

            zed::make_file_executable(&binary_path)
                .map_err(|e| format!("Failed to make http-lsp executable: {e}"))?;

            // Remove old versions to save disk space
            cleanup_old_versions(&version_dir);
        }

        zed::set_language_server_installation_status(
            language_server_id,
            &LanguageServerInstallationStatus::None,
        );

        self.cached_binary_path = Some(binary_path.clone());
        Ok(binary_path)
    }
}

impl zed::Extension for HttpExtension {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = self.language_server_binary_path(language_server_id, worktree)?;

        // Читаем аргументы из настроек, если они есть
        let mut args = vec![];
        if let Ok(settings) = LspSettings::for_worktree("http-lsp", worktree) {
            if let Some(binary_settings) = settings.binary {
                if let Some(settings_args) = binary_settings.arguments {
                    args = settings_args;
                }
            }
        }

        Ok(zed::Command {
            command: binary,
            args,
            env: vec![],
        })
    }

    fn language_server_initialization_options(
        &mut self,
        _server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<serde_json::Value>> {
        // Pass workspace root so the LSP can find .env files
        let root = worktree.root_path();
        Ok(Some(serde_json::json!({
            "workspaceRoot": root,
        })))
    }
}

zed::register_extension!(HttpExtension);

// ── Helpers ───────────────────────────────────────────────────────────────────

fn asset_name_for(os: Os, arch: Architecture) -> Result<String> {
    let os_str = match os {
        Os::Linux => "linux",
        Os::Mac => "macos",
        Os::Windows => "windows",
    };
    let arch_str = match arch {
        Architecture::Aarch64 => "aarch64",
        Architecture::X8664 => "x86_64",
        _ => return Err(format!("Unsupported architecture: {:?}", arch)),
    };
    let ext = if matches!(os, Os::Windows) { "zip" } else { "tar.gz" };
    Ok(format!("{BINARY_NAME}-{os_str}-{arch_str}.{ext}"))
}

fn binary_name_for(os: Os) -> &'static str {
    match os {
        Os::Windows => "http-lsp.exe",
        _ => "http-lsp",
    }
}

/// Remove all version directories except the current one.
fn cleanup_old_versions(current_version_dir: &str) {
    if let Ok(entries) = std::fs::read_dir(".") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("http-lsp-") && name != current_version_dir {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}
