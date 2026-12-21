//! blackdoor-lsp: a language server for Blackdoor's BDScript (.bd).
//!
//! Speaks LSP over stdin/stdout. `blackdoor-lsp --version` prints the version.

mod analysis;
mod ast;
mod catalog;
mod features;
mod format;
mod imports;
mod parser;
mod semantic;
mod server;
mod syntax;
mod text;
mod types;

use tower_lsp_server::{LspService, Server};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("blackdoor-lsp {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let (service, socket) = LspService::new(server::Backend::new);
    Server::new(tokio::io::stdin(), tokio::io::stdout(), socket).serve(service).await;
}
