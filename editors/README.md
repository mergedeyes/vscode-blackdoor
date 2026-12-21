# Blackdoor scripts in other editors

Two parts make up support for `.bd` scripts outside VS Code:

- **The language server**, `blackdoor-lsp`, does everything that needs to understand the script: diagnostics, completion narrowed by type, hover docs, signature help, go to definition, references, the outline, tick-cost lenses, formatting, and semantic tokens (names colored by what they are). It works in any editor with an LSP client.
- **Highlighting files** for each editor live in this folder. They are generated from the same API catalog as the VS Code grammar, so every editor colors the same keywords and game functions.

| Editor | Highlighting | Language server | Files |
| --- | --- | --- | --- |
| VS Code, VSCodium, Cursor, Windsurf | the extension ([Marketplace](https://marketplace.visualstudio.com/items?itemName=mergedeyes.blackdoor), [Open VSX](https://open-vsx.org/extension/mergedeyes/blackdoor)) | bundled | |
| [Neovim](#neovim) 0.11+ | Vim syntax, or tree-sitter | built in | [vim/](vim) |
| [Vim](#vim) 9 | Vim syntax | through an LSP plugin | [vim/](vim) |
| [Emacs](#emacs) 27+ | `blackdoor-mode` | Eglot (built in since 29) or lsp-mode | [emacs/](emacs) |
| [Helix](#helix) | tree-sitter | built in | [helix/](helix) |
| [Zed](#zed) | tree-sitter (an extension) | downloaded by the extension | [zed/](zed) |
| [Sublime Text](#sublime-text) 4 | `.sublime-syntax` | the LSP package | [sublime/](sublime) |
| [Kate, KWrite, KDevelop](#kate-kwrite-and-kdevelop) | KSyntaxHighlighting | built in | [kate/](kate) |
| [JetBrains IDEs](#jetbrains-ides) | the VS Code grammar, as a TextMate bundle | the LSP4IJ plugin | |
| [Notepad++](#notepad) | User Defined Language, with calltips | | [notepad++/](notepad++) |
| [micro](#micro) | syntax file | | [micro/](micro) |
| [nano](#nano) | syntax file | | [nano/](nano) |
| [bat, iced-code-editor and other syntect users](#bat-iced-code-editor-and-other-tools-built-on-syntect) | `.sublime-syntax` | | [sublime/](sublime) |

To get the files, download `blackdoor-editors.zip` from the [latest release](https://github.com/mergedeyes/vscode-blackdoor/releases/latest) or clone the repository.

## The language server

Each [release](https://github.com/mergedeyes/vscode-blackdoor/releases/latest) has `blackdoor-lsp` for your platform. Unpack it to a folder on your `PATH`, then check it with `blackdoor-lsp --version`.

| Platform | Archive |
| --- | --- |
| Linux x64 | `blackdoor-lsp-x86_64-unknown-linux-musl.tar.gz` |
| Linux arm64 | `blackdoor-lsp-aarch64-unknown-linux-musl.tar.gz` |
| macOS Apple silicon | `blackdoor-lsp-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `blackdoor-lsp-x86_64-apple-darwin.tar.gz` |
| Windows x64 | `blackdoor-lsp-x86_64-pc-windows-msvc.zip` |
| Windows arm64 | `blackdoor-lsp-aarch64-pc-windows-msvc.zip` |

`SHA256SUMS` in the release lists their checksums. To build the server yourself instead, run this from a clone of the repository (it needs [Rust](https://rustup.rs) 1.85 or later):

```sh
cargo install --path server
```

The server speaks LSP over stdin and stdout. It reads these settings from its initialization options, and the first two also from the `blackdoor` section of `workspace/didChangeConfiguration`:

| Setting | Default | |
| --- | --- | --- |
| `tickCostLens` | `true` | Show the estimated tick cost of one iteration above every `for` and `while` loop |
| `importPaths` | `[]` | Extra folders searched for the scripts named in `import` statements, besides the workspace folders. Add the game's mount folder (`mount` in the game opens it) to resolve imports of the scripts that live there. A path may start with `~/`; a relative path is taken from the first workspace folder |
| `semanticTokens` | `true` | Send semantic tokens (initialization options only) |

The server notices new, renamed and deleted scripts by asking the editor to watch `.bd` files, including those in the `importPaths` folders. An editor that doesn't watch files for its servers (Neovim on Linux, for one) still works: the server reads the folder again when you open a script it didn't know.

## Neovim

Clone the repository (or unpack `blackdoor-editors.zip`), then add this to your `init.lua`:

```lua
vim.opt.rtp:append(vim.fn.expand("~/src/vscode-blackdoor/editors/vim"))
vim.filetype.add({ extension = { bd = "blackdoor" } })

vim.lsp.config("blackdoor", {
  cmd = { "blackdoor-lsp" },
  filetypes = { "blackdoor" },
  root_markers = { "blackdoor.conf", ".git" },
  -- init_options = { importPaths = { "/path/to/the/mount/folder" } },
})
vim.lsp.enable("blackdoor")
```

That gives the Vim syntax highlighting, indentation and comments, and the language server. The server's semantic tokens color names on top: your own functions, parameters, the game's functions (as `defaultLibrary`), fields and `Color` constants.

Neovim maps `.bd` to JSON on its own; `vim.filetype.add` overrides that.

### Tree-sitter (optional)

The tree-sitter grammar gives finer highlighting. The highlight queries are already in `editors/vim/queries/`; build the parser with the [tree-sitter CLI](https://tree-sitter.github.io/tree-sitter/creating-parsers/1-getting-started.html) and a C compiler:

```sh
cd ~/src/vscode-blackdoor/tree-sitter-blackdoor
tree-sitter build -o ~/.local/share/nvim/site/parser/blackdoor.so
```

Then start it for Blackdoor buffers:

```lua
vim.api.nvim_create_autocmd("FileType", {
  pattern = "blackdoor",
  callback = function() vim.treesitter.start() end,
})
```

With nvim-treesitter you can register the grammar as a custom parser instead (URL `https://github.com/mergedeyes/vscode-blackdoor`, location `tree-sitter-blackdoor`); how depends on its version, so see its README.

## Vim

```vim
set runtimepath+=~/src/vscode-blackdoor/editors/vim
filetype plugin indent on
syntax on
```

With vim-plug: `Plug 'mergedeyes/vscode-blackdoor', { 'rtp': 'editors/vim' }`.

Vim has no LSP client of its own. With [yegappan/lsp](https://github.com/yegappan/lsp):

```vim
call LspAddServer([#{name: 'blackdoor-lsp', filetype: ['blackdoor'], path: 'blackdoor-lsp', args: []}])
```

## Emacs

`blackdoor-mode` brings highlighting, indentation, comments and imenu, and registers the language server with Eglot and lsp-mode.

```elisp
(add-to-list 'load-path "~/src/vscode-blackdoor/editors/emacs")
(require 'blackdoor-mode)
(add-hook 'blackdoor-mode-hook #'eglot-ensure) ; or #'lsp with lsp-mode
```

On Emacs 29 or later, `package-vc` can install it straight from the repository:

```elisp
(package-vc-install '(blackdoor-mode :url "https://github.com/mergedeyes/vscode-blackdoor"
                                     :lisp-dir "editors/emacs"))
```

Settings for the server go through Eglot's workspace configuration:

```elisp
(setq-default eglot-workspace-configuration
              '(:blackdoor (:importPaths ["/path/to/the/mount/folder"])))
```

`blackdoor-indent-offset` (default 4) and `blackdoor-lsp-command` (default `("blackdoor-lsp")`) can be customized.

## Helix

1. Add the contents of [helix/languages.toml](helix/languages.toml) to `~/.config/helix/languages.toml`.
2. Copy [helix/runtime/queries/blackdoor](helix/runtime/queries/blackdoor) to `~/.config/helix/runtime/queries/blackdoor`.
3. Fetch and build the grammar: `hx --grammar fetch && hx --grammar build`.

`hx --health blackdoor` shows whether the grammar, the queries and the server were found.

## Zed

The extension is not in Zed's extension registry yet. To install it from a clone, run **zed: install dev extension** from the command palette and pick the `editors/zed` folder. Zed needs Rust installed through rustup to build it.

The extension uses `blackdoor-lsp` from your `PATH` when it finds one, and otherwise downloads it from the latest release. Settings go in Zed's `settings.json`:

```json
{
  "lsp": {
    "blackdoor-lsp": {
      "initialization_options": { "importPaths": ["/path/to/the/mount/folder"] },
      "binary": { "path": "/path/to/blackdoor-lsp" }
    }
  }
}
```

## Sublime Text

Open **Preferences → Browse Packages…** and copy the `sublime` folder there as `Blackdoor`. That brings highlighting, comment toggling, indentation and functions in **Goto Symbol**.

For the language server, install [LSP](https://packagecontrol.io/packages/LSP) with Package Control, then add the server in **Preferences → Package Settings → LSP → Settings**:

```json
{
  "clients": {
    "blackdoor-lsp": {
      "enabled": true,
      "command": ["blackdoor-lsp"],
      "selector": "source.blackdoor"
    }
  },
  "semantic_highlighting": true
}
```

## Kate, KWrite and KDevelop

Copy [kate/blackdoor.xml](kate/blackdoor.xml) to `~/.local/share/org.kde.syntax-highlighting/syntax/` (on Windows, `%LOCALAPPDATA%\org.kde.syntax-highlighting\syntax\`) and restart. Kate then picks the *Blackdoor* mode for `.bd` files.

For the language server, open **Settings → Configure Kate → LSP Client → User Server Settings** and add:

```json
{
  "servers": {
    "blackdoor": {
      "command": ["blackdoor-lsp"],
      "highlightingModeRegex": "^Blackdoor$",
      "rootIndicationFileNames": ["blackdoor.conf"]
    }
  }
}
```

## JetBrains IDEs

IntelliJ IDEA, PyCharm, Rider and the other JetBrains IDEs read VS Code grammars. Open **Settings → Editor → TextMate Bundles**, click **+** and pick the root folder of a clone of this repository.

For the language server, install the [LSP4IJ](https://plugins.jetbrains.com/plugin/23257-lsp4ij) plugin. Add a server with the command `blackdoor-lsp`, and map it to the file name pattern `*.bd`.

## Notepad++

1. **Language → User Defined Language → Define your language… → Import…**, then pick [notepad++/blackdoor.udl.xml](notepad++/blackdoor.udl.xml), or [notepad++/blackdoor_dark.udl.xml](notepad++/blackdoor_dark.udl.xml) for a dark theme. Restart Notepad++.
2. For completion and calltips, copy [notepad++/autoCompletion/Blackdoor.xml](notepad++/autoCompletion/Blackdoor.xml) to the `autoCompletion` folder where Notepad++ is installed, for example `C:\Program Files\Notepad++\autoCompletion\`. Then turn on **Settings → Preferences → Auto-Completion → Function completion** and **Function parameters hint on input**.

User Defined Languages can only match words: the game's function names are colored wherever they appear, not just in calls.

## micro

```sh
mkdir -p ~/.config/micro/syntax && cp micro/blackdoor.yaml ~/.config/micro/syntax/
```

## nano

```sh
mkdir -p ~/.local/share/nano && cp nano/blackdoor.nanorc ~/.local/share/nano/
echo 'include "~/.local/share/nano/blackdoor.nanorc"' >> ~/.nanorc
```

## bat, iced-code-editor and other tools built on syntect

[syntect](https://github.com/trishume/syntect), the highlighter behind bat, delta and [iced-code-editor](https://docs.rs/iced-code-editor), reads Sublime syntaxes. For bat:

```sh
mkdir -p "$(bat --config-dir)/syntaxes"
cp sublime/Blackdoor.sublime-syntax "$(bat --config-dir)/syntaxes/"
bat cache --build
```

In a program built on syntect, add `Blackdoor.sublime-syntax` to its `SyntaxSetBuilder`.

## For maintainers

`npm run editors` writes these files from the catalog, the TextMate grammar and the default colors in `package.json`. `npm run check` (and CI) fails when one is out of date. Change [scripts/gen-editors.mjs](../scripts/gen-editors.mjs), not the files:

- `sublime/Blackdoor.sublime-syntax` (converted from the TextMate grammar) and `sublime/syntax_test_blackdoor.bd` (the grammar tests)
- `vim/syntax/blackdoor.vim`, `kate/blackdoor.xml`, `micro/blackdoor.yaml`, `nano/blackdoor.nanorc`
- `notepad++/blackdoor.udl.xml`, `notepad++/blackdoor_dark.udl.xml`, `notepad++/autoCompletion/Blackdoor.xml`
- the word lists between the `GENERATED` markers in `emacs/blackdoor-mode.el`
- the tree-sitter highlight queries: `tree-sitter-blackdoor/queries/highlights.scm`, `vim/queries/blackdoor/highlights.scm` (Neovim), `helix/runtime/queries/blackdoor/highlights.scm` and `zed/languages/blackdoor/highlights.scm`. Each editor names captures its own way.

The rest is written by hand: the Vim ftdetect, ftplugin and indent files, the Emacs mode outside the markers, the Sublime preferences, the Helix config and indent queries, and the Zed extension.

The tree-sitter grammar is in [tree-sitter-blackdoor/](../tree-sitter-blackdoor). After changing `grammar.js` or `src/scanner.c`, run `tree-sitter generate --abi 14` and `tree-sitter test` there. The generated `src/` is committed, because Zed, Helix and Neovim build the parser from the repository, and CI checks that it matches. ABI 14 keeps it loadable by older editors.

Zed and Helix fetch the grammar at the commit named by `rev` in [zed/extension.toml](zed/extension.toml) and [helix/languages.toml](helix/languages.toml). They compile only `tree-sitter-blackdoor/src/`. A commit can't name itself, so after a commit that changes `src/`, run `npm run tree-sitter:rev` and commit the result. The publish workflow refuses to release while the revs are stale.

To list the extension in Zed's registry, test it in Zed at the commit you mean to submit, then open a pull request on [zed-industries/extensions](https://github.com/zed-industries/extensions). It adds this repository as the submodule `extensions/blackdoor` and this entry to that repository's `extensions.toml` (plural; this repository has none):

```toml
[blackdoor]
submodule = "extensions/blackdoor"
path = "editors/zed"
version = "0.1.0"
```

`version` must equal the one in [zed/extension.toml](zed/extension.toml) at that commit. Zed requires a license file in the extension's own folder, which is why `editors/zed/` has a copy of `LICENSE`.
