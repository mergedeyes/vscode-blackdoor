# Roadmap

Reference project: [BD-Extension](https://github.com/Procdox/BD-Extension) (MIT). It has a
parser with type deduction. This extension stays lexical (no parser) on purpose until the language
features below need one.

## Where things stand (2.0.0, docs v2)

| Feature | vscode-blackdoor | BD-Extension |
| --- | --- | --- |
| Syntax highlighting (v2: `try`/`catch`, `render:`, `none`, `Color.*`) | yes | v1 only |
| Full API function list (154, generated from the docs) | yes | v1 only |
| Custom default colors | yes | no |
| `# @param` lines | comment color, same as in-game | separate colors per part |
| Hover docs: overloads, tick cost, required tool, docs link | yes | flat signature |
| Hover docs for object properties | yes, by field name | yes, type-aware |
| Autocomplete | yes | no |
| Signature help | yes | no |
| Outline / document symbols | yes | no |
| Diagnostics (syntax, type mismatch) | no | yes |
| Type deduction | no | yes |
| Go to definition | no | yes |
| Snippets | no | no |
| Marketplace release + CI | yes | no |

### Why lexical

Hover, completion and signature help read only the current line, plus a per-version scan of the
file for `func`/`var` names. They are instant and cannot desync from a half-typed line. The cost
is that the receiver type of `x.something` is unknown, so:

- properties are matched by field name, not by the type of the thing before the dot
- a method name on several types (e.g. `contains`, `size`) shows every variant

Type deduction (Phase 2) closes that gap.

## Phase 1: Polish

- [x] Generate the API catalog from the docs (`npm run docs:fetch && npm run docs:gen`)
- [x] Generate the grammar's function lists from the catalog; `npm run check` fails on drift
- [x] Commit a `package-lock.json` so CI can use `npm ci`
- [ ] Icon (128x128 PNG, `"icon"` in package.json)
- [ ] Snippets: `func`, `if`/`elif`/`else`, `for ... in`, `while`, `try`/`catch`, a `render:` loop
      with `open_panel()`/`get_event()`, connect-and-crack boilerplate
- [ ] Grammar regression tests with `vscode-tmgrammar-test`, using `examples/sample.bd` as the base
- [ ] Pipeline: run `npm run check` and `vsce package` on PRs
- [ ] Also publish to Open VSX (VSCodium and other forks)
- [ ] Verify how `configurationDefaults` for `editor.tokenColorCustomizations` behaves when a user
      already has their own rules; if it gets replaced instead of merged, document it or switch approach
- [ ] Decide on the `.bd` conflict: both extensions register `.bd` under different language IDs
      (`blackdoor` vs `bdscript`); with both installed, VS Code picks one. Either document it or align IDs
- [ ] Ask the game's developer about documented return shapes, so the v1 leftovers in `RETURNS`
      (`src/data/api.ts`) can be checked or replaced

## Phase 2: Diagnostics (v2-specific ones first)

Some valuable checks need no full parser, only indentation-aware block tracking:

- [ ] **Non-free call inside `render:`**: a hard runtime error in v2. Every catalog entry already
      knows whether it is free (`cost.kind === "free"`), so this is a lookup per call in the block
      (including calls to the file's own functions that make costed calls)
- [ ] `render:` used without an `open_panel()` anywhere in the script
- [ ] `prompt()` used inside a larger expression (only valid as a statement of its own)
- [ ] Inline `get_param(name, fallback)` while a `# @param name` line exists (the fallback never runs)
- [ ] Unknown function called (not in the catalog and not defined in the file)

Then the parser-based ones. Options, roughly in order of effort:

1. **Port the BD-Extension parser** (MIT into GPL-3.0 is fine, keep its license notice) and update
   it for v2 syntax. Use `src/data/api.ts` as the builtin/API source instead of its `builtins.ts`.
2. **Own language server in Rust** (`tower-lsp`). Most work, but reusable in Neovim, Helix, Zed.

Once a parser exists:
- [ ] Diagnostics for syntax errors and type mismatches
- [ ] Type deduction, then narrow property/method hover and completion to the receiver's type
- [ ] Go to definition

## Phase 3: v2 editor features

- [ ] Hover and completion for `# @param` names inside `get_param("...")`
- [ ] Estimated tick cost of a loop body (statement baseline + listed extra ticks), as a CodeLens
- [ ] Completion of known event names for `daemon_listen()` / `emit_event()`
- [ ] Completion of `kind` strings for `encode`/`decode`/`hash` (`"base64"`, `"hex"`, ...)

## Phase 4: Open items carried over from BD-Extension

- [ ] Detect variables shadowing builtins or API names (functions already show it on hover)
- [ ] Detect use of variables leaked out of flow statements
- [ ] Detect redeclaration within the same scope
- [ ] Resolve `import "name"` along blackdoor.conf's `path`

## Later / depends on the game

- [ ] Send scripts to the game client directly. The game ships an OpenAPI spec for a local file API
      under the in-game `/mnt` dir (see the docs' *Extending Blackdoor* page)
- [ ] Formatter (indentation, spacing around operators)
