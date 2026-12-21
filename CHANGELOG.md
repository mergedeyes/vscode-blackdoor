# Changelog

## Unreleased

### Added
- Support for other editors, described in [editors/README.md](editors/README.md):
  - Every GitHub release has the `blackdoor-lsp` language server for Linux, macOS and
    Windows (x64 and arm64), with `SHA256SUMS`, and `blackdoor-editors.zip` with the files below.
  - A tree-sitter grammar (`tree-sitter-blackdoor/`) with highlight queries for Neovim,
    Helix and Zed.
  - A Zed extension that downloads the language server from the latest release.
  - Highlighting for Vim and Neovim (with indentation), Emacs (`blackdoor-mode`, with
    indentation, imenu, and Eglot and lsp-mode setup), Sublime Text and tools built on
    syntect such as bat, Kate, Notepad++ (with calltips), micro and nano. It is generated
    from the same catalog as the VS Code grammar (`npm run editors`).
- The language server sends semantic tokens: your functions, parameters, imports, the game's
  functions and methods, fields and `Color.*` names, each colored by kind. The extension turns
  them off in VS Code, where the grammar's colors match the game.

### Changed
- The language server asks the editor to watch `.bd` files and `blackdoor.conf` itself,
  including those in `blackdoor.importPaths`, so new, renamed and deleted scripts are found in
  every editor. Where an editor doesn't watch files for its servers, opening a script the
  server didn't know reads the folders again. The extension no longer runs its own watcher.
- `blackdoor-lsp --version`, and the version the server reports to editors, is now the
  extension's version. It said 0.1.0.

## 2.1.2

### Fixed
- `log(msg, color)` is no longer flagged as passing too many arguments. The color
  form, such as `log("done", Color.green)`, is documented in the game's API quick reference.
- The ternary `x ? y : z` is no longer reported as a syntax error. It is parsed with the
  loosest binding, as in the game, so `a or b ? 1 : 2` tests `a or b`. Both branches are
  checked, the result's type joins both branch types, the formatter spaces it as
  `x ? a : b`, and `?` is highlighted as an operator.

## 2.1.1

### Changed
- Icon changed to official .bd image. Thank you to Static Signal for the provided image and approval.

## 2.1.0

### Added
- A language server, `blackdoor-lsp` (Rust), bundled for Windows, macOS and Linux
  (x64 and arm64). It parses the whole script and deduces types, which brings:
  - diagnostics: syntax errors, unknown names and functions with suggestions, block
    scope (`if`/`for`/`while`/`try` variables used after the block), use before
    declaration, redeclaration, argument counts and types, invalid choices such as
    `encode(x, "base65")`, unknown `Color.*` names, type mistakes, and the v2 runtime
    rules: costed calls in `render:` (also through your own functions), `render:`
    without `open_panel()`, `prompt()` inside an expression, `get_param` fallbacks that
    never apply, `# @param` lines the game ignores, and `daemon_listen()` callbacks
  - hover and completion narrowed to the receiver's type (`res.` after
    `var res = crack(conn)` lists only `crack()`'s fields)
  - go to definition, find references and highlighting, across `import`ed scripts;
    imports resolve like in the game, including `blackdoor.conf`'s `path=`
  - the estimated tick cost per iteration above every `for` and `while` loop
  - a formatter (*Format Document*)
  - completion inside strings: `# @param` names in `get_param()`, event names for
    `daemon_listen()`/`emit_event()`, `kind` choices, and script names in `import`
- **Blackdoor: Send Script to Game** writes the script into the running game's `/mnt`
  through the game's local API (editor title button, editor and explorer context menus),
  and `blackdoor.game.sendOnSave` does it on every save
- All 19 structural events the game knows (`file_change`, `trace_started`,
  `daemon_fired`, ...) with their payloads: in completion, on hover over an event name,
  and as the type of a daemon callback's parameter (`func on_auth(p):` with
  `daemon_listen("auth_attempt", on_auth)` knows `p.user`)
- `e.column` and `e.suggestion` on the error bound by `catch e:`, and `object.remove(key)`
- `npm run live:check` compares the catalog with the running game's own registry
- Snippets: `func`, `if`/`elif`/`else`, `for`, `while`, `try`/`catch`, `# @param` with
  `get_param`, a panel loop, connect-and-crack and a daemon listener
- An icon
- Settings `blackdoor.server.enabled`, `blackdoor.server.path`, `blackdoor.tickCostLens`,
  `blackdoor.importPaths`, `blackdoor.game.sendOnSave` and `blackdoor.game.apiFile`; commands *Blackdoor: Restart Language Server*,
  *Add Default Colors to Settings* and *Show Output*
- A one-time notice when a `textMateRules` list in your settings replaces the default
  colors, and when another extension opened a `.bd` file in its own language mode
- Published to Open VSX as well

### Fixed
- `su()` returns a connection object (it was listed as returning `bool`), and
  `connect()` no longer lists the fields `port` and `ssh_denied`, which the game
  doesn't have. Both checked against the game's API
- The `auth_attempt` event fires on a successful login, not on every attempt

### Changed
- Without a server binary for the platform, or with `blackdoor.server.enabled` off,
  the previous built-in providers are used (no diagnostics, lenses or formatting)
- Requires VS Code 1.91 or newer
- The extension is bundled with esbuild

## 2.0.0

Reworked for the Blackdoor v2 [language](https://blackdoor.tools/docs/2/language/)
and [API](https://blackdoor.tools/docs/2/api/) docs.

### Added
- v2 language: `try`/`catch`, `pass`, `render:` blocks, `none`, `Color.*` constants
- v2 builtins: `round`, `floor`, `ceil`, `raise`, `prompt`, `get_args`; `size()` on strings and lists
- The full v2 API (154 functions, up from ~80): script panels (`term_*`, `get_event`,
  `open_panel`), script windows (`ui_form`, `ui_list`, `ui_progress`), daemons, events,
  FTP, databases, encoding, filesystem permissions (`chmod`, `chown`, `stat`), challenge
  ports, pair play and more
- Hover shows every call shape, the tick cost (or "free, usable in `render:`"), the shop
  tool a function requires and a link to its docs page
- Completions: API functions, builtins, keywords, `Color.*`, methods and result fields
  after `.`, and the file's own functions and variables
- Signature help with every overload
- Outline / breadcrumbs / Go to Symbol for `func` and top-level `var`
- Hover for `catch e:` error fields (`e.message`, `e.line`), and for the file's own
  functions, including a note when one shadows an API function
- Indentation for `try`/`catch`/`render:`; dedent after `return`/`break`/`continue`/`pass`
- `npm run docs:fetch` / `docs:gen` generate the API catalog from the official docs;
  `npm run grammar` generates the grammar's function lists from the catalog, and
  `npm run check` (run on publish) fails if they drift

### Changed
- API signatures follow v2, e.g. `connect(target, port)` (optional credential),
  `crack(conn)` / `crack(conn, username)`, `sqli(url)`, `cmd_inject(url)`,
  `pivot_clear()`, `whoami()` / `whoami(conn)`, `my_files()` / `my_files(path)`
- Types are written the v2 way (`number`, `string`, `bool`, `list`, `object`, `none`)
- Descriptions are rewritten; v1 return-field lists are kept only where v2 is silent

### Removed
- `null` (v2 uses `none`) and the `?` operator, which v2 does not have

## 1.2.0

### Added
- Hover docs for builtins, API functions and methods: signature, description,
  typed arguments and return type, rendered from a static catalog (`src/data/api.ts`)
- Hovering a returned-object field (e.g. `res.success`) shows its type and which
  function returns it
- Hover help for keywords
- TypeScript build: `npm run compile` / `watch`, `F5` launches an Extension
  Development Host

### Changed
- The extension is now a code extension (has a `main` and an `out/` build),
  not grammar-only. The pipeline installs deps and compiles before publishing.
- API/builtin docs are adapted from BD-Extension (MIT); see README credits

## 1.1.0

### Fixed
- Properties named like builtins (`f.type`) were highlighted as function calls
- Chained calls (`f.name.ends_with(...)`) marked the middle part as a module
- Unterminated strings leaked their color into all following lines
- `==`, `!=`, `+=`, `<<`, `>>` are now single tokens; `^ ~ & | ?` are highlighted
- `as` is now a keyword; removed `none`, `print`, `args` which are not part of the language

### Added
- Full game API highlighting (`support.function.api.blackdoor`)
- Missing builtins: `range`, `get_param`, `parse_target`
- `true`/`false`/`null` now get a color
- Auto-closing and surrounding for `{}` and single quotes

### Changed
- Grammar reduced from 16 to 13 rules: the previously unused `property` rule is now active,
  redundant `module-call`, `function-definition` and `declaration` rules were removed
- Color defaults grouped by color: orange keywords, light grey variables and properties,
  purple functions, blue literals, dark grey comments, punctuation and operators
- Release pipeline publishes on version tags only

## 1.0.0
- Initial release: syntax highlighting and language configuration
