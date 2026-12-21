# Blackdoor (.bd) for VS Code

<!-- github-only: left out of the Marketplace page, which refuses SVGs from other hosts -->
[![vscode-blackdoor](https://readme.cards/c/Ih_0oFx46LkR.svg)](https://readme.cards)
<!-- /github-only -->

Language support for `.bd` scripts (BDScript) from the game [Blackdoor](https://store.steampowered.com/app/4562430/Blackdoor/), following the **v2** [language](https://blackdoor.tools/docs/2/language/) and [API](https://blackdoor.tools/docs/2/api/) docs.

Install it from the [VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=mergedeyes.blackdoor) or, for VSCodium and other forks, from [Open VSX](https://open-vsx.org/extension/mergedeyes/blackdoor).

## Features

- **Diagnostics** while you type: syntax errors, unknown names and functions, scope mistakes, wrong argument counts and types, and the v2 rules the game enforces at runtime (see [below](#diagnostics))
- **Type-aware hover and completion**: the extension follows what each variable holds, so `res.` after `var res = crack(conn)` offers `success`, `progress`, `password` ..., and `name.` on a string offers string methods only
- **Hover docs** for every builtin, API function, method and keyword:
  - every call shape (`crack(conn)` / `crack(conn, username)`), typed parameters and return type
  - **tick cost** (`+3 ticks`, or *free, usable in `render:`*), the **shop tool it needs** (`requires CryptoKit ($500)`) and its category
  - a link to the function's page in the official docs
  - returned-object fields (`res.success`, `ev.zone_id`, `e.message` in a `catch e:` block)
  - the type of your own variables and the fields of your own object literals
  - event names in `daemon_listen()`/`emit_event()` with the payload they carry; a daemon callback's parameter gets that payload's fields
- **Completions** for API functions, builtins, keywords, `Color.*`, the file's own functions and variables, plus inside strings: `# @param` names in `get_param("...")`, event names in `daemon_listen()`/`emit_event()`, `kind` strings for `encode`/`decode`/`hash`, and script names in `import "..."`
- **Signature help** while typing arguments, with every overload of the function
- **Go to definition, find references and highlighting** for variables, functions, parameters and `# @param` names, across files for `import`ed scripts
- **Send to Game**: push the open script into the running game's `/mnt` with one click, or on every save (see [below](#sending-scripts-to-the-game))
- **Tick cost per loop iteration** above every `for` and `while` (`~5 ticks per iteration`), counting the statement baseline, each call's extra ticks and the bodies of your own functions
- **Formatter** (*Format Document*): re-indents blocks and normalizes spacing around operators, commas and brackets; comments and line breaks stay where they are, only runs of more than two blank lines are shortened
- **Snippets** for `func`, `if`/`elif`/`else`, `for`, `while`, `try`/`catch`, `# @param` with `get_param`, a panel loop with `open_panel()`/`get_event()`/`render:`, connect-and-crack, and a daemon listener
- **Outline**, breadcrumbs and *Go to Symbol* for `func`, top-level `var`, `import` and `# @param`
- **Highlighting** for the whole v2 language: `var`/`func`, `if`/`elif`/`else`, `for`/`while`, `try`/`catch`, `pass`, `render:` blocks, `none`, `Color.*` constants, bitwise operators, strings and comments. API functions and builtins are colored only when called, so a variable named `save` or a property like `f.type` is not mistaken for a function
- Comment toggling, bracket and quote auto-closing, auto-indent after `if`/`for`/`while`/`func`/`try`/`catch`/`render:` lines and dedent after `return`/`break`/`continue`/`pass`

Most of this comes from a small language server, `blackdoor-lsp`, written in Rust and bundled for Windows, macOS and Linux (x64 and arm64). Where no server binary is available, or with `blackdoor.server.enabled` turned off, the extension falls back to its built-in providers: highlighting, hover, completion, signature help and outline still work, matched by name instead of by type, and there are no diagnostics, lenses or formatting.

## Diagnostics

**Errors**

- Syntax: unclosed brackets and strings, a missing `:`, `*=`/`/=` (BDScript only has `+=` and `-=`), `?` and `!`, `in` outside a `for` header, a stray `elif`/`else`/`catch`
- Unknown names and functions (with a *did you mean* suggestion), a name used before its `var`, a variable used after the `if`/`for`/`while`/`try` block it was declared in (those blocks have their own scope), and a second `var` or `func` with the same name in one scope
- A wrong number of arguments for API functions, builtins, your own functions and functions of imported scripts; an invalid choice such as `encode(x, "base65")` or `open_panel("table")`; an unknown `Color.*` name
- `render:` blocks: any call that costs ticks, including your own functions that make one, is a runtime error in v2
- `prompt()` inside a larger expression (it only works as a statement of its own)
- `daemon_listen()` callbacks: the function must be defined at the top level, take exactly one parameter, and be passed by name instead of called
- Type mistakes where the type is certain: arithmetic on strings or lists, a method that doesn't exist on the receiver (`"abc".append(1)`), a field read from a string or number, calling something that isn't a function, indexing a list with a string

**Warnings**

- A variable that shadows an API function, and a call that hits such a variable instead of the API function
- `render:` in a script that never calls `open_panel()`
- `get_param("name", fallback)` when a `# @param name` line exists: the fallback never applies (shown faded)
- `get_param("name")` with neither a `# @param name` line nor a fallback, and `# @param` lines below the first line of code (the game ignores them)
- An argument of the wrong type, like a number where the API expects a string

**Information and hints**

- Your own `func` replaces an API function or builtin of the same name in this script
- A field that the docs don't list for that API result. Many result shapes are undocumented in v2, so this is a hint, not an error

## Settings

| Setting | Default | |
| --- | --- | --- |
| `blackdoor.server.enabled` | `true` | Run the language server. Off: built-in providers only |
| `blackdoor.server.path` | `""` | Use this `blackdoor-lsp` executable instead of the bundled one (user settings only) |
| `blackdoor.tickCostLens` | `true` | Show the tick cost above loops |
| `blackdoor.importPaths` | `[]` | Extra folders to search for `import`ed scripts, such as the game's mount folder |
| `blackdoor.game.sendOnSave` | `false` | Send a script to the running game whenever you save it |
| `blackdoor.game.apiFile` | `""` | The game's `external/api.json`, if it isn't found on its own (user settings only) |

### Imports

`import "name"` is resolved the way the game does it: a script with that name anywhere in the workspace folders (and `blackdoor.importPaths`), preferring the folders listed in `blackdoor.conf`'s `path=` line. If your scripts live in the game's mount folder (`mount` in-game, see [Extending Blackdoor](https://blackdoor.tools/docs/2/extending/)), open that folder in VS Code or add it to `blackdoor.importPaths`. An import that can't be found isn't an error, since the script may exist only in the game; names from it are then not checked.

## Sending scripts to the game

While Blackdoor runs, it serves a small [local API](https://blackdoor.tools/docs/2/extending/) for tools like this one. **Blackdoor: Send Script to Game** (the cloud button in the editor title, or right-click a `.bd` file) writes the script into the game's `/mnt`, keeping its path in the workspace folder: `lib/utils.bd` becomes `/mnt/lib/utils.bd`, so `import "utils"` finds it in-game. An existing file with that name is replaced. Turn on `blackdoor.game.sendOnSave` to send on every save.

The extension finds the game through the `external/api.json` file it writes on launch, in the usual Godot data folders (including Steam's Proton prefix on Linux). It only talks to `127.0.0.1`.

You don't need this if you edit the game's mount folder directly (`mount` in-game opens it): the game picks up saved changes there within a couple of seconds.

## Colors

The extension ships a default color scheme inspired by the in-game editor. It only targets `*.blackdoor` scopes, so other languages are unaffected. To change a color, add your own rule in `settings.json`:

```json
"editor.tokenColorCustomizations": {
  "textMateRules": [
    { "scope": "support.function.api.blackdoor", "settings": { "foreground": "#FF8800" } }
  ]
}
```

**If you already have a `textMateRules` list in your settings, it replaces the extension's defaults instead of adding to them** (VS Code merges this setting key by key). The extension tells you once when that happens. Run **Blackdoor: Add Default Colors to Settings** to copy its rules into your list, then edit them there. Rules scoped to a theme (`"[Default Dark Modern]": { "textMateRules": [...] }`) don't have this problem.

Use **Developer: Inspect Editor Tokens and Scopes** to find the scope of any token.

## Scope reference

All scopes end in `.blackdoor`.

| Token | Scope | Default color |
| --- | --- | --- |
| `if`, `for`, `try`, `catch`, `pass`, `return`, `import`, ... | `keyword.control` | orange `#DB9E45` |
| `render` (in `render:`) | `keyword.control.render` | orange |
| `and`, `or`, `not`, `in` | `keyword.operator.word` | orange |
| `var`, `func` | `storage.type` | orange |
| variables | `variable.other` | light grey `#B8B8B8` |
| properties (`conn.success`) | `variable.other.property` | light grey |
| `log`, `len`, `range`, `round`, ... | `support.function.builtin` | purple `#9A88DD` |
| `connect`, `crack`, `term_write`, ... | `support.function.api` | purple |
| `.lower()` | `support.function.method` | purple |
| other calls | `entity.name.function` | purple |
| strings | `string.quoted` | blue `#49B3E3` |
| numbers | `constant.numeric` | blue |
| `true`, `false`, `none` | `constant.language` | blue |
| `Color` / `.red` in `Color.red` | `support.class.color` / `support.constant.color` | blue |
| comments, including `# @param` lines | `comment.line.number-sign` | dark grey `#9A9A9A` |
| `( ) [ ] { } , : ;` | `punctuation` | dark grey |
| `.` | `punctuation` / `punctuation.accessor` | dark grey |
| operators | `keyword.operator` | dark grey |
| escapes (`\n`) | `constant.character.escape` | dark grey |

`# @param` lines are highlighted as plain comments on purpose, as in the game's editor.

## Another extension also opens `.bd` files

[BD-Extension](https://github.com/Procdox/BD-Extension) registers `.bd` too, under the language id `bdscript`. With both installed, VS Code picks one of them for each file. When it picks the other one, this extension offers once to make Blackdoor the default. To do it by hand, add this to your settings:

```json
"files.associations": { "*.bd": "blackdoor" }
```

You can also switch a single file with **Change Language Mode** in the status bar.

## Other editors

The language server, `blackdoor-lsp`, is a plain [LSP](https://microsoft.github.io/language-server-protocol/) server over stdio. Each [GitHub release](https://github.com/mergedeyes/vscode-blackdoor/releases/latest) has it for Linux, macOS and Windows, along with highlighting for other editors: a tree-sitter grammar, syntax files and a Zed extension. [editors/README.md](editors/README.md) explains the setup for Neovim, Vim, Emacs, Helix, Zed, Sublime Text, Kate, JetBrains IDEs, Notepad++, micro, nano and bat.

## Development

- `npm install` once, then `npm run compile` (or `npm run watch`) to type-check
- `npm run server` builds the language server in release mode (needs [Rust](https://rustup.rs)) and copies it to `server/bin/`. When running from source, the extension also finds `cargo build` output in `server/target/`
- Press `F5` to launch an Extension Development Host (it bundles `src/` into `dist/` with esbuild first), open [examples/sample.bd](examples/sample.bd) and hover around
- `npm run check` compiles, verifies that the grammar and `server/catalog.json` are in sync with the catalog, and runs the lexical/catalog and grammar tests (publishing runs it too)
- `cargo test`, `cargo clippy` and `cargo fmt` in `server/` for the language server. CI runs both halves on every pull request
- One version for everything: `npm run set-version` copies `package.json`'s version into the language server, the Zed extension, the Emacs mode and the grammar (`npm run set-version -- 2.2.0` sets a new one and turns the CHANGELOG's `## Unreleased` into `## 2.2.0`). `npm run check` fails when they differ. A release does this itself: run the Publish workflow with the new version (see the top of [publish.yml](.github/workflows/publish.yml)); it also creates the GitHub release with the server binaries
- `npm run live:check` compares the catalog with the running game's own registry (function names, tick costs, argument counts, methods, events and their payloads, the connection and error shapes, keywords). Start Blackdoor first

### Updating to new game docs

The API catalog is generated from the official docs, so a game update is mostly mechanical:

1. `npm run docs:fetch` downloads the docs into `docs-cache/v2/` (git-ignored)
2. `npm run docs:gen` regenerates [src/data/api.generated.ts](src/data/api.generated.ts): names, call shapes, parameter types and choices, tick cost, required tool, category and docs link
3. `npm run compile`: the compiler names every new function that still needs a one-line summary in [src/data/api.ts](src/data/api.ts), and every removed one
4. `npm run grammar` rewrites the grammar's function lists from the catalog
5. `npm run catalog` exports the catalog to [server/catalog.json](server/catalog.json), which the language server embeds; rebuild the server afterwards
6. `npm run editors` rewrites the highlighting files for [other editors](editors/README.md)
7. With the updated game running, `npm run live:check` lists anything the docs and the game disagree on

Summaries and return shapes in `api.ts` are written by hand; the docs' own text is not bundled.

## Known limitations

- The v2 docs describe few return values. The game's API confirms what `connect()`/`su()` return, the `catch` error and the event payloads; for other functions, where the docs say nothing, field lists are carried over from v1 and may be stale, so fields outside those lists only get a hint
- Types are deduced within a script and across imports, but not through values the game hands back without a documented shape; those stay unchecked
- Tick costs are estimates from the documented costs: the server doesn't know how many times a loop runs, or the cost of an `import`ed script's top level

## Credits

- API facts come from the official [Blackdoor docs](https://blackdoor.tools/docs/2/)
- The v1 return-field lists and object methods were adapted from [BD-Extension](https://github.com/Procdox/BD-Extension) by Andrew (pb_ozai), MIT licensed

## License

GPL-3.0
