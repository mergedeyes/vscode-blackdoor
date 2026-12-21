# Roadmap

Reference project: [BD-Extension](https://github.com/Procdox/BD-Extension) (MIT), which has a
parser with type deduction for v1.

## Where things stand (unreleased, docs v2, checked against game 2.0.0)

| Feature | vscode-blackdoor | BD-Extension |
| --- | --- | --- |
| Syntax highlighting (v2: `try`/`catch`, `render:`, `none`, `Color.*`) | yes, with grammar tests | v1 only |
| Full API function list (generated from the docs) | yes | v1 only |
| Custom default colors | yes | no |
| `# @param` lines | comment color, same as in-game | separate colors per part |
| Hover docs: overloads, tick cost, required tool, docs link | yes | flat signature |
| Hover docs for object properties | yes, type-aware | yes, type-aware |
| Autocomplete | yes, type-aware | no |
| Signature help | yes | no |
| Outline / document symbols | yes | no |
| Diagnostics (syntax, scope, types, v2 runtime rules) | yes | yes (v1) |
| Type deduction | yes | yes |
| Go to definition / references | yes, across imports | definition |
| Tick-cost lenses | yes | no |
| Formatter | yes | no |
| Snippets | yes | no |
| Marketplace + Open VSX release, CI on PRs | yes | no |
| Send scripts to the running game | yes | no |
| Other editors (Neovim, Vim, Emacs, Helix, Zed, Sublime, Kate, Notepad++, ...) | yes | no |

### Architecture

The language features live in a Rust language server (`server/`, `tower-lsp-server`): lexer,
recursive-descent parser, scope resolution, type inference, checks, and the LSP features. It
embeds `server/catalog.json`, which `npm run catalog` exports from the TypeScript catalog with
the hover markdown pre-rendered, so the server and the extension show the same docs.

The extension starts the server when a binary is available (bundled per platform, the
`blackdoor.server.path` setting, or `cargo build` output when running from source) and otherwise
registers the older lexical providers (`src/hover.ts`, `completion.ts`, ...), which match fields
and methods by name.

## Phase 1: Polish

- [x] Generate the API catalog from the docs (`npm run docs:fetch && npm run docs:gen`)
- [x] Generate the grammar's function lists from the catalog; `npm run check` fails on drift
- [x] Commit a `package-lock.json` so CI can use `npm ci`
- [x] Icon (`images/icon.png`, rendered from `images/icon.svg`)
- [x] Snippets: `func`, `if`/`elif`/`else`, `for ... in`, `while`, `try`/`catch`, a `render:` loop
      with `open_panel()`/`get_event()`, connect-and-crack boilerplate, `# @param`, daemon listener
- [x] Grammar regression tests with `vscode-tmgrammar-test` (`test/grammar/`, part of `npm run check`)
- [x] Pipeline: `.github/workflows/ci.yml` runs the server checks, `npm run check` and `vsce package`
      on PRs and pushes to main
- [x] Also publish to Open VSX (VSCodium and other forks): `publish.yml` does it when the
      `OVSX_PAT` secret is set
- [x] Verify how `configurationDefaults` for `editor.tokenColorCustomizations` behaves when a user
      already has their own rules. Result (VS Code 1.150): a top-level `textMateRules` in user or
      workspace settings **replaces** the defaults; theme-scoped rules and other keys merge; when two
      extensions contribute `textMateRules` defaults, only one wins. Documented in the README; the
      extension says so once and offers *Blackdoor: Add Default Colors to Settings*
- [x] Decide on the `.bd` conflict: keep the id `blackdoor` (renaming would break users' settings),
      document `files.associations`, and offer once to set it when VS Code opened a `.bd` file in
      another extension's language
- [x] Check the catalog against the game's live registry instead of asking the developer:
      `npm run live:check`. Result (game 2.0.0): all 143 functions, tick costs and argument counts
      match; fixed `su()` (returns a connection) and `connect()` (no `port`/`ssh_denied`), added the
      error fields `column`/`suggestion`, `object.remove()` and 19 events with payloads. The API has
      no return shapes for other functions, so the v1 leftovers in `RETURNS` stay unverified; ask
      the developer to expose them (e.g. a `returns` field in `/api/functions`)

## Phase 2: Diagnostics

- [x] **Non-free call inside `render:`**, also through the file's own functions (`render-cost`)
- [x] `render:` used without an `open_panel()` (or only `open_panel("log")`) (`render-no-panel`)
- [x] `prompt()` used inside a larger expression (`prompt-position`)
- [x] Inline `get_param(name, fallback)` while a `# @param name` line exists (`param-fallback`)
- [x] Unknown function called, with a suggestion (`unknown-function`)
- [x] Parser route: own language server in Rust (reusable in Neovim, Helix, Zed)
- [x] Diagnostics for syntax errors and type mismatches
- [x] Type deduction, then narrow property/method hover and completion to the receiver's type
- [x] Go to definition (and references, highlights)

## Phase 3: v2 editor features

- [x] Hover and completion for `# @param` names inside `get_param("...")`
- [x] Estimated tick cost of a loop body (statement baseline + listed extra ticks), as a CodeLens
- [x] Completion of known event names for `daemon_listen()` / `emit_event()`
- [x] Completion of `kind` strings for `encode`/`decode`/`hash` (`"base64"`, `"hex"`, ...), plus
      a diagnostic for invalid ones

## Phase 4: Open items carried over from BD-Extension

- [x] Detect variables shadowing builtins or API names (`shadows-api`, `shadowed-call`)
- [x] Detect use of variables leaked out of flow statements (`out-of-scope`)
- [x] Detect redeclaration within the same scope (`redeclared`)
- [x] Resolve `import "name"` along blackdoor.conf's `path` (plus `blackdoor.importPaths`)

## Later / depends on the game

- [x] Send scripts to the game client directly, through the local API
      (`POST /v1/files/{filePath}` under the in-game `/mnt`): *Blackdoor: Send Script to Game* and
      `blackdoor.game.sendOnSave`
- [x] Formatter (indentation, spacing around operators)

## Other editors

- [x] Attach the `blackdoor-lsp` binaries to GitHub releases, with checksums
- [x] Semantic tokens from the server (functions, parameters, game API and `Color.*` by kind);
      off in VS Code, where the grammar's colors match the game
- [x] The server watches `.bd` files and `blackdoor.conf` itself, including `importPaths`
- [x] A tree-sitter grammar (`tree-sitter-blackdoor/`) with highlight queries for Neovim, Helix
      and Zed, and a Zed extension
- [x] Highlighting generated from the catalog for Vim, Emacs (a major mode), Sublime Text and
      syntect, Kate, Notepad++, micro and nano (`npm run editors`); setup in `editors/README.md`
- [ ] Test the Helix, Zed, Notepad++ and JetBrains setups in the real editors
- [ ] Submit the Zed extension to the Zed registry

## Ideas

- Two-way sync with the game's `/mnt` through `POST /v1/updates` (pull in-game edits back)
- Read the player's unlocked functions (`unlocked` in `/api/functions`) and warn about calls
  to locked ones
- Rename symbol, code actions (quick fixes for *did you mean*, adding a `# @param` line)
