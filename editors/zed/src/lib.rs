//! Zed extension for Blackdoor's BDScript (.bd): the tree-sitter grammar for
//! highlighting, and blackdoor-lsp for everything else.
//!
//! The language server comes from, in this order: the `lsp.blackdoor-lsp.binary`
//! setting, `blackdoor-lsp` on the PATH, or the latest GitHub release of
//! mergedeyes/vscode-blackdoor, downloaded once per version.

use std::fs;
use zed_extension_api::{self as zed, settings::LspSettings, LanguageServerId, Result};

const REPO: &str = "mergedeyes/vscode-blackdoor";
const SERVER: &str = "blackdoor-lsp";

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
        _ => {
            return Err(format!(
                "{SERVER} has no build for this platform; put one on your PATH"
            ))
        }
    })
}

impl Blackdoor {
    fn download(&mut self, id: &LanguageServerId) -> Result<String> {
        if let Some(path) = &self.downloaded {
            if fs::metadata(path).is_ok_and(|m| m.is_file()) {
                return Ok(path.clone());
            }
        }
        zed::set_language_server_installation_status(
            id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );
        let release = zed::latest_github_release(
            REPO,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;
        let (os, arch) = zed::current_platform();
        let windows = os == zed::Os::Windows;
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
            .ok_or_else(|| format!("release {} of {REPO} has no {name}", release.version))?;

        let dir = format!("{SERVER}-{}", release.version);
        let path = format!("{dir}/{SERVER}{}", if windows { ".exe" } else { "" });
        if !fs::metadata(&path).is_ok_and(|m| m.is_file()) {
            zed::set_language_server_installation_status(
                id,
                &zed::LanguageServerInstallationStatus::Downloading,
            );
            zed::download_file(&asset.download_url, &dir, kind)
                .map_err(|e| format!("downloading {name}: {e}"))?;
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
