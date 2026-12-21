//! The LSP glue: document store, configuration, and request handlers.

use crate::analysis::{Analysis, analyze};
use crate::features::{self, CompletionEnv, pos, range};
use crate::format;
use crate::imports::{Index, Resolver};
use crate::semantic;
use crate::syntax::{Diag, Severity, Tag};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tower_lsp_server::jsonrpc::Result;
use tower_lsp_server::ls_types::*;
use tower_lsp_server::{Client, LanguageServer};

struct Doc {
    text: String,
    version: i32,
    path: Option<PathBuf>,
    analysis: Arc<Analysis>,
}

#[derive(Clone, PartialEq)]
struct Config {
    tick_lens: bool,
    import_paths: Vec<String>,
    /// Offer semantic tokens. Read once, from the initialization options:
    /// VS Code turns them off to keep its grammar's colors.
    semantic_tokens: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { tick_lens: true, import_paths: Vec::new(), semantic_tokens: true }
    }
}

impl Config {
    /// Reads `{ tickCostLens, importPaths, semanticTokens }` (initialization
    /// options or the `blackdoor` settings section), keeping current values for
    /// missing keys.
    fn merged(&self, v: &Value) -> Config {
        let mut c = self.clone();
        if let Some(b) = v.get("tickCostLens").and_then(Value::as_bool) {
            c.tick_lens = b;
        }
        if let Some(a) = v.get("importPaths").and_then(Value::as_array) {
            c.import_paths = a.iter().filter_map(|x| x.as_str().map(String::from)).collect();
        }
        if let Some(b) = v.get("semanticTokens").and_then(Value::as_bool) {
            c.semantic_tokens = b;
        }
        c
    }
}

/// How the client can watch files for us.
#[derive(Clone, Copy, Default, PartialEq)]
enum Watching {
    /// It can't (or won't be asked to): the index is rebuilt when an
    /// unindexed script is opened.
    #[default]
    No,
    /// Globs relative to the workspace folders.
    Workspace,
    /// Also patterns under other folders (the import paths).
    Anywhere,
}

const WATCH_ID: &str = "blackdoor-files";

#[derive(Default)]
struct State {
    docs: HashMap<Uri, Doc>,
    roots: Vec<PathBuf>,
    index: Index,
    config: Config,
    watching: Watching,
}

impl State {
    fn rebuild_index(&mut self) {
        let mut roots = self.roots.clone();
        for p in &self.config.import_paths {
            let path = expand_home(p);
            let path = if path.is_absolute() { path } else { self.roots.first().map(|r| r.join(&path)).unwrap_or(path) };
            if !roots.contains(&path) {
                roots.push(path);
            }
        }
        self.index = Index::build(roots);
    }

    /// What to ask the client to watch: scripts and blackdoor.conf in the
    /// workspace, and scripts under the import paths when it can.
    fn watchers(&self) -> Vec<FileSystemWatcher> {
        let mut w: Vec<FileSystemWatcher> = ["**/*.bd", "**/blackdoor.conf", "**/.config/blackdoor.conf"]
            .iter()
            .map(|g| FileSystemWatcher { glob_pattern: GlobPattern::String(g.to_string()), kind: None })
            .collect();
        if self.watching == Watching::Anywhere {
            for root in self.index.roots.iter().filter(|r| !self.roots.contains(r)) {
                if let Some(uri) = Uri::from_file_path(root) {
                    w.push(FileSystemWatcher {
                        glob_pattern: GlobPattern::Relative(RelativePattern { base_uri: OneOf::Right(uri), pattern: "**/*.bd".into() }),
                        kind: None,
                    });
                }
            }
        }
        w
    }

    fn analyze(&self, text: &str, path: Option<&Path>) -> Analysis {
        let open = |p: &Path| self.docs.values().find(|d| d.path.as_deref() == Some(p)).map(|d| d.text.clone());
        let resolver = Resolver { index: &self.index, open: &open, current: path };
        analyze(text, &resolver)
    }
}

fn expand_home(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}

pub struct Backend {
    client: Client,
    state: RwLock<State>,
}

impl Backend {
    pub fn new(client: Client) -> Self {
        Backend { client, state: RwLock::new(State::default()) }
    }

    /// Analyse a document (and the open documents that import it), store the
    /// results, then publish diagnostics.
    async fn update(&self, uri: Uri, text: String, version: i32) {
        let mut publish: Vec<(Uri, Vec<Diagnostic>, i32)> = Vec::new();
        {
            let mut st = self.state.write().unwrap();
            let path = uri.to_file_path().map(|p| p.into_owned());
            let analysis = Arc::new(st.analyze(&text, path.as_deref()));
            publish.push((uri.clone(), to_diagnostics(&analysis.diags), version));
            st.docs.insert(uri.clone(), Doc { text, version, path: path.clone(), analysis });
            if let Some(path) = path {
                let dependents: Vec<Uri> = st
                    .docs
                    .iter()
                    .filter(|(u, d)| **u != uri && d.analysis.imports.iter().any(|i| i.file.as_deref() == Some(path.as_path())))
                    .map(|(u, _)| u.clone())
                    .collect();
                for u in dependents {
                    let (text, path, version) = {
                        let d = &st.docs[&u];
                        (d.text.clone(), d.path.clone(), d.version)
                    };
                    let a = Arc::new(st.analyze(&text, path.as_deref()));
                    publish.push((u.clone(), to_diagnostics(&a.diags), version));
                    st.docs.get_mut(&u).unwrap().analysis = a;
                }
            }
        }
        for (u, d, v) in publish {
            self.client.publish_diagnostics(u, d, Some(v)).await;
        }
    }

    /// Re-analyse every open document (after the workspace or settings changed).
    async fn refresh_all(&self) {
        let docs: Vec<(Uri, String, i32)> = {
            let st = self.state.read().unwrap();
            st.docs.iter().map(|(u, d)| (u.clone(), d.text.clone(), d.version)).collect()
        };
        for (u, t, v) in docs {
            self.update(u, t, v).await;
        }
    }

    /// Asks the client to report changes to scripts (again, after the import
    /// paths changed), so new and deleted scripts reach the index.
    async fn watch_files(&self, replace: bool) {
        let watchers = {
            let st = self.state.read().unwrap();
            if st.watching == Watching::No {
                return;
            }
            st.watchers()
        };
        if replace {
            let gone = Unregistration { id: WATCH_ID.into(), method: "workspace/didChangeWatchedFiles".into() };
            let _ = self.client.unregister_capability(vec![gone]).await;
        }
        let options = DidChangeWatchedFilesRegistrationOptions { watchers };
        let registration = Registration {
            id: WATCH_ID.into(),
            method: "workspace/didChangeWatchedFiles".into(),
            register_options: serde_json::to_value(options).ok(),
        };
        if let Err(e) = self.client.register_capability(vec![registration]).await {
            self.client.log_message(MessageType::WARNING, format!("Couldn't ask the editor to watch .bd files: {e}")).await;
        }
    }

    fn with_doc<T>(&self, uri: &Uri, f: impl FnOnce(&Doc, &State) -> T) -> Option<T> {
        let st = self.state.read().unwrap();
        st.docs.get(uri).map(|d| f(d, &st))
    }
}

fn to_diagnostics(diags: &[Diag]) -> Vec<Diagnostic> {
    diags
        .iter()
        .map(|d| Diagnostic {
            range: range(d.span),
            severity: Some(match d.severity {
                Severity::Error => DiagnosticSeverity::ERROR,
                Severity::Warning => DiagnosticSeverity::WARNING,
                Severity::Info => DiagnosticSeverity::INFORMATION,
                Severity::Hint => DiagnosticSeverity::HINT,
            }),
            code: Some(NumberOrString::String(d.code.to_string())),
            source: Some("blackdoor".into()),
            message: d.message.clone(),
            tags: (d.tag == Tag::Unnecessary).then(|| vec![DiagnosticTag::UNNECESSARY]),
            ..Default::default()
        })
        .collect()
}

fn location(path: Option<PathBuf>, current: &Uri, span: crate::syntax::Span) -> Option<Location> {
    let uri = match path {
        Some(p) => Uri::from_file_path(p)?,
        None => current.clone(),
    };
    Some(Location { uri, range: range(span) })
}

impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        {
            let mut st = self.state.write().unwrap();
            #[allow(deprecated)]
            let mut roots: Vec<PathBuf> =
                params.workspace_folders.unwrap_or_default().iter().filter_map(|f| f.uri.to_file_path().map(|p| p.into_owned())).collect();
            #[allow(deprecated)]
            if roots.is_empty() {
                if let Some(p) = params.root_uri.as_ref().and_then(|u| u.to_file_path()) {
                    roots.push(p.into_owned());
                }
            }
            st.roots = roots;
            if let Some(opts) = &params.initialization_options {
                st.config = st.config.merged(opts);
            }
            let files = params.capabilities.workspace.as_ref().and_then(|w| w.did_change_watched_files);
            st.watching = match files {
                Some(f) if f.dynamic_registration == Some(true) && f.relative_pattern_support == Some(true) => Watching::Anywhere,
                Some(f) if f.dynamic_registration == Some(true) => Watching::Workspace,
                _ => Watching::No,
            };
            st.rebuild_index();
        }
        let semantic_tokens = self.state.read().unwrap().config.semantic_tokens.then(|| {
            SemanticTokensServerCapabilities::SemanticTokensOptions(SemanticTokensOptions {
                legend: semantic::legend(),
                full: Some(SemanticTokensFullOptions::Bool(true)),
                range: None,
                ..Default::default()
            })
        });
        Ok(InitializeResult {
            server_info: Some(ServerInfo { name: "blackdoor-lsp".into(), version: Some(env!("CARGO_PKG_VERSION").into()) }),
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                completion_provider: Some(CompletionOptions {
                    trigger_characters: Some(vec![".".into(), "\"".into(), "'".into()]),
                    resolve_provider: Some(true),
                    ..Default::default()
                }),
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec!["(".into(), ",".into()]),
                    retrigger_characters: Some(vec![")".into()]),
                    ..Default::default()
                }),
                definition_provider: Some(OneOf::Left(true)),
                references_provider: Some(OneOf::Left(true)),
                document_highlight_provider: Some(OneOf::Left(true)),
                document_symbol_provider: Some(OneOf::Left(true)),
                code_lens_provider: Some(CodeLensOptions { resolve_provider: Some(false) }),
                document_formatting_provider: Some(OneOf::Left(true)),
                semantic_tokens_provider: semantic_tokens,
                ..Default::default()
            },
            ..Default::default()
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.client.log_message(MessageType::INFO, format!("blackdoor-lsp {} ready", env!("CARGO_PKG_VERSION"))).await;
        self.watch_files(false).await;
    }

    async fn shutdown(&self) -> Result<()> {
        Ok(())
    }

    async fn did_open(&self, p: DidOpenTextDocumentParams) {
        {
            // A script created since the index was built, in an editor that
            // doesn't report file changes.
            let mut st = self.state.write().unwrap();
            if st.watching == Watching::No {
                if let Some(path) = p.text_document.uri.to_file_path() {
                    if st.index.missing(&path) {
                        st.rebuild_index();
                    }
                }
            }
        }
        self.update(p.text_document.uri, p.text_document.text, p.text_document.version).await;
    }

    async fn did_change(&self, p: DidChangeTextDocumentParams) {
        // Full sync: the last change holds the whole text.
        if let Some(c) = p.content_changes.into_iter().last() {
            self.update(p.text_document.uri, c.text, p.text_document.version).await;
        }
    }

    async fn did_close(&self, p: DidCloseTextDocumentParams) {
        self.state.write().unwrap().docs.remove(&p.text_document.uri);
        self.client.publish_diagnostics(p.text_document.uri, Vec::new(), None).await;
    }

    async fn did_change_configuration(&self, p: DidChangeConfigurationParams) {
        let changed_paths = {
            let mut st = self.state.write().unwrap();
            let section = p.settings.get("blackdoor").cloned().unwrap_or(p.settings);
            let next = st.config.merged(&section);
            let paths_changed = next.import_paths != st.config.import_paths;
            st.config = next;
            if paths_changed {
                st.rebuild_index();
            }
            paths_changed
        };
        if changed_paths {
            self.watch_files(true).await;
            self.refresh_all().await;
        }
        let _ = self.client.code_lens_refresh().await;
    }

    async fn did_change_watched_files(&self, _: DidChangeWatchedFilesParams) {
        self.state.write().unwrap().rebuild_index();
        self.refresh_all().await;
    }

    async fn hover(&self, p: HoverParams) -> Result<Option<Hover>> {
        let tp = p.text_document_position_params;
        Ok(self
            .with_doc(&tp.text_document.uri, |d, st| features::hover(&d.analysis, pos(tp.position), st.roots.first().map(|r| r.as_path())))
            .flatten())
    }

    async fn completion(&self, p: CompletionParams) -> Result<Option<CompletionResponse>> {
        let tp = p.text_document_position;
        Ok(self
            .with_doc(&tp.text_document.uri, |d, st| {
                let scripts = st.index.names();
                let env = CompletionEnv { scripts: &scripts };
                features::completion(&d.analysis, &d.text, pos(tp.position), &env)
            })
            .map(CompletionResponse::Array))
    }

    async fn completion_resolve(&self, item: CompletionItem) -> Result<CompletionItem> {
        Ok(features::resolve(item))
    }

    async fn signature_help(&self, p: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let tp = p.text_document_position_params;
        let previous = p.context.and_then(|c| c.active_signature_help).and_then(|h| h.active_signature);
        Ok(self
            .with_doc(&tp.text_document.uri, |d, _| features::signature_help(&d.analysis, &d.text, pos(tp.position), previous))
            .flatten())
    }

    async fn goto_definition(&self, p: GotoDefinitionParams) -> Result<Option<GotoDefinitionResponse>> {
        let tp = p.text_document_position_params;
        let uri = tp.text_document.uri.clone();
        Ok(self
            .with_doc(&uri, |d, _| features::definition(&d.analysis, pos(tp.position)))
            .flatten()
            .and_then(|(path, span)| location(path, &uri, span))
            .map(GotoDefinitionResponse::Scalar))
    }

    async fn references(&self, p: ReferenceParams) -> Result<Option<Vec<Location>>> {
        let tp = p.text_document_position;
        let uri = tp.text_document.uri.clone();
        Ok(self.with_doc(&uri, |d, _| {
            features::references(&d.analysis, pos(tp.position))
                .into_iter()
                .map(|s| Location { uri: uri.clone(), range: range(s) })
                .collect()
        }))
    }

    async fn document_highlight(&self, p: DocumentHighlightParams) -> Result<Option<Vec<DocumentHighlight>>> {
        let tp = p.text_document_position_params;
        Ok(self.with_doc(&tp.text_document.uri, |d, _| {
            features::references(&d.analysis, pos(tp.position))
                .into_iter()
                .map(|s| DocumentHighlight { range: range(s), kind: None })
                .collect()
        }))
    }

    async fn document_symbol(&self, p: DocumentSymbolParams) -> Result<Option<DocumentSymbolResponse>> {
        Ok(self.with_doc(&p.text_document.uri, |d, _| DocumentSymbolResponse::Nested(features::symbols(&d.analysis))))
    }

    async fn code_lens(&self, p: CodeLensParams) -> Result<Option<Vec<CodeLens>>> {
        Ok(self.with_doc(&p.text_document.uri, |d, st| if st.config.tick_lens { features::tick_lenses(&d.analysis) } else { Vec::new() }))
    }

    async fn semantic_tokens_full(&self, p: SemanticTokensParams) -> Result<Option<SemanticTokensResult>> {
        Ok(self.with_doc(&p.text_document.uri, |d, _| {
            SemanticTokensResult::Tokens(SemanticTokens { result_id: None, data: semantic::encode(&semantic::tokens(&d.analysis)) })
        }))
    }

    async fn formatting(&self, p: DocumentFormattingParams) -> Result<Option<Vec<TextEdit>>> {
        let opts = format::Options { tab_size: p.options.tab_size, insert_spaces: p.options.insert_spaces };
        Ok(self
            .with_doc(&p.text_document.uri, |d, _| {
                let out = format::format(&d.text, &d.analysis, &opts)?;
                if out == d.text {
                    return Some(Vec::new());
                }
                let lines = d.text.split('\n').count() as u32;
                let whole = Range::new(Position::new(0, 0), Position::new(lines, 0));
                Some(vec![TextEdit { range: whole, new_text: out }])
            })
            .flatten())
    }
}
