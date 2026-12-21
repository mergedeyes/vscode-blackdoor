//! Zed extension for Blackdoor's BDScript (.bd): the tree-sitter grammar for
//! highlighting, and blackdoor-lsp for everything else.
//!
//! The language server comes from, in this order: the `lsp.blackdoor-lsp.binary`
//! setting, `blackdoor-lsp` on the PATH, or the latest GitHub release of
//! mergedeyes/vscode-blackdoor, downloaded once per version. When GitHub can't
//! be reached, a version downloaded earlier is used.

use std::fs;
use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

const REPO: &str = "mergedeyes/vscode-blackdoor";
const SERVER: &str = "blackdoor-lsp";
/// Appended to errors about getting the server.
const HELP: &str = "Install blackdoor-lsp \
    (https://github.com/mergedeyes/vscode-blackdoor/blob/main/editors/README.md#the-language-server), \
    or set lsp.blackdoor-lsp.binary.path in Zed's settings.";

struct Blackdoor {
    downloaded: Option<String>,
}

/// The Rust target the release names its archives after.
fn target(os: zed::Os, arch: zed::Architecture) -> Result<&'static str> {
    use zed::{Architecture as A, Os};
    Ok(match (os, arch) {
        (Os::Mac, A::Aarch64) => "aarch64-apple-darwin",
        (Os::Mac, A::X8664) => "x86_64-apple-darwin",
        (Os::Linux, A::Aarch64) => "aarch64-unknown-linux-musl",
        (Os::Linux, A::X8664) => "x86_64-unknown-linux-musl",
        (Os::Windows, A::Aarch64) => "aarch64-pc-windows-msvc",
        (Os::Windows, A::X8664) => "x86_64-pc-windows-msvc",
        _ => return Err(format!("{SERVER} has no build for this platform. {HELP}")),
    })
}

/// The executable inside a `blackdoor-lsp-<version>` folder.
fn executable(dir: &str, windows: bool) -> String {
    format!("{dir}/{SERVER}{}", if windows { ".exe" } else { "" })
}

fn is_file(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// A server downloaded earlier, for when GitHub can't be reached.
fn earlier_download(windows: bool) -> Option<String> {
    fs::read_dir(".").ok()?.flatten().find_map(|entry| {
        let name = entry.file_name().into_string().ok()?;
        let path = executable(&name, windows);
        (name.starts_with(&format!("{SERVER}-")) && is_file(&path)).then_some(path)
    })
}

impl Blackdoor {
    fn download(&mut self, id: &LanguageServerId) -> Result<String> {
        if let Some(path) = &self.downloaded {
            if is_file(path) {
                return Ok(path.clone());
            }
        }
        let (os, arch) = zed::current_platform();
        let windows = os == zed::Os::Windows;
        zed::set_language_server_installation_status(
            id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );
        let release = match zed::latest_github_release(
            REPO,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        ) {
            Ok(release) => release,
            Err(e) => {
                zed::set_language_server_installation_status(
                    id,
                    &zed::LanguageServerInstallationStatus::None,
                );
                if let Some(path) = earlier_download(windows) {
                    self.downloaded = Some(path.clone());
                    return Ok(path);
                }
                return Err(format!(
                    "{SERVER} is not on your PATH, and no GitHub release of {REPO} \
                     to download it from was found ({e}). {HELP}"
                ));
            }
        };
        let (extension, kind) = if windows {
            ("zip", zed::DownloadedFileType::Zip)
        } else {
            ("tar.gz", zed::DownloadedFileType::GzipTar)
        };
        let name = format!("{SERVER}-{}.{extension}", target(os, arch)?);
        let asset = release
            .assets
            .iter()
            .find(|a| a.name == name)
            .ok_or_else(|| {
                format!(
                    "Release {} of {REPO} has no {name}. {HELP}",
                    release.version
                )
            })?;

        let dir = format!("{SERVER}-{}", release.version);
        let path = executable(&dir, windows);
        if !is_file(&path) {
            zed::set_language_server_installation_status(
                id,
                &zed::LanguageServerInstallationStatus::Downloading,
            );
            zed::download_file(&asset.download_url, &dir, kind)
                .map_err(|e| format!("Downloading {name} failed: {e}. {HELP}"))?;
            zed::make_file_executable(&path)?;
            // Older versions.
            for entry in fs::read_dir(".").map_err(|e| e.to_string())?.flatten() {
                if entry
                    .file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with(SERVER) && n != dir)
                {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        zed::set_language_server_installation_status(
            id,
            &zed::LanguageServerInstallationStatus::None,
        );
        self.downloaded = Some(path.clone());
        Ok(path)
    }
}

impl zed::Extension for Blackdoor {
    fn new() -> Self {
        Blackdoor { downloaded: None }
    }

    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary = LspSettings::for_worktree(SERVER, worktree)
            .ok()
            .and_then(|s| s.binary);
        let args = binary
            .as_ref()
            .and_then(|b| b.arguments.clone())
            .unwrap_or_default();
        let env = binary
            .as_ref()
            .and_then(|b| b.env.clone())
            .map(|e| e.into_iter().collect())
            .unwrap_or_default();
        let command = match binary
            .and_then(|b| b.path)
            .or_else(|| worktree.which(SERVER))
        {
            Some(path) => path,
            None => self.download(id)?,
        };
        Ok(zed::Command { command, args, env })
    }

    /// `lsp.blackdoor-lsp.initialization_options`: `tickCostLens`,
    /// `importPaths`, `semanticTokens`.
    fn language_server_initialization_options(
        &mut self,
        _id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<zed::serde_json::Value>> {
        Ok(LspSettings::for_worktree(SERVER, worktree)
            .ok()
            .and_then(|s| s.initialization_options))
    }

    /// `lsp.blackdoor-lsp.settings`, read again whenever they change.
    fn language_server_workspace_configuration(
        &mut self,
        _id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<zed::serde_json::Value>> {
        Ok(LspSettings::for_worktree(SERVER, worktree)
            .ok()
            .and_then(|s| s.settings))
    }
}

zed::register_extension!(Blackdoor);
