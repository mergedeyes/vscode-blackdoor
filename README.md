# Blackdoor (.bd) for VS Code

Language support for `.bd` scripts (BDScript) from the game [Blackdoor](https://store.steampowered.com/app/4562430/Blackdoor/), following the **v2** [language](https://blackdoor.tools/docs/2/language/) and [API](https://blackdoor.tools/docs/2/api/) docs.

## Features

- **Highlighting** for the whole v2 language: `var`/`func`, `if`/`elif`/`else`, `for`/`while`, `try`/`catch`, `pass`, `render:` blocks, `none`, `Color.*` constants, bitwise operators, strings and comments
- **All 154 API functions and every language builtin** are recognized, but only when called. A variable named `save` or a property like `f.type` is not mistaken for a function
- **Hover docs** for every builtin, API function, method and keyword:
  - every call shape (`crack(conn)` / `crack(conn, username)`), typed parameters and return type
  - **tick cost** (`+3 ticks`, or *free, usable in `render:`*), the **shop tool it needs** (`requires CryptoKit ($500)`) and its category
  - a link to the function's page in the official docs
  - returned-object fields (`res.success`, `ev.zone_id`, `e.message` in a `catch e:` block)
- **Completions** for API functions, builtins, keywords, `Color.*`, methods and known result fields after a `.`, plus the functions and variables in the current file
- **Signature help** while typing arguments, with every overload of the function
- **Outline**, breadcrumbs and *Go to Symbol* for `func` and top-level `var`
- The script's own `func` wins over an API function with the same name, and its hover says what it shadows
- Comment toggling, bracket and quote auto-closing, auto-indent after `if`/`for`/`while`/`func`/`try`/`catch`/`render:` lines and dedent after `return`/`break`/`continue`/`pass`

## How the docs are matched

Hover, completion and signature help are driven by a static catalog of the game's API, not by analysing your script. They are instant and never get confused by a half-typed line. The extension decides what to show from the shape around the cursor:

- `crack(` shows the `crack` function
- `.lower(` shows the string `lower` method
- `conn.user` (not a call) shows the `user` field and which functions return it
- `Color.red` shows the named color

Because there is no type inference, a method name that exists on more than one type (like `contains` or `size`, on both strings and lists) shows every matching variant, and fields are matched by name.

## Colors

The extension ships a default color scheme inspired by the in-game editor. It only targets `*.blackdoor` scopes, so other languages are unaffected. To change a color, add your own rule in `settings.json`:

```json
"editor.tokenColorCustomizations": {
  "textMateRules": [
    { "scope": "support.function.api.blackdoor", "settings": { "foreground": "#FF8800" } }
  ]
}
```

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

## Development

- `npm install` once, then `npm run compile` (or `npm run watch`)
- Press `F5` to launch an Extension Development Host, open [examples/sample.bd](examples/sample.bd) and hover around
- `npm run check` compiles, verifies the grammar is in sync with the catalog and runs the lexical/catalog tests (publishing runs it too)

### Updating to new game docs

The API catalog is generated from the official docs, so a game update is mostly mechanical:

1. `npm run docs:fetch` downloads the docs into `docs-cache/v2/` (git-ignored)
2. `npm run docs:gen` regenerates [src/data/api.generated.ts](src/data/api.generated.ts): names, call shapes, parameter types, tick cost, required tool, category and docs link
3. `npm run compile`: the compiler names every new function that still needs a one-line summary in [src/data/api.ts](src/data/api.ts), and every removed one
4. `npm run grammar` rewrites the grammar's function lists from the catalog

Summaries and return shapes in `api.ts` are written by hand; the docs' own text is not bundled.

## Known limitations

- No per-variable type inference, so fields and methods are matched by name, not by the receiver's type
- The v2 docs describe few return values. Where they say nothing, field lists are carried over from v1 and may be stale
- No diagnostics yet (see [ROADMAP.md](https://github.com/mergedeyes/vscode-blackdoor/blob/main/ROADMAP.md))

## Credits

- API facts come from the official [Blackdoor docs](https://blackdoor.tools/docs/2/)
- The v1 return-field lists and object methods were adapted from [BD-Extension](https://github.com/Procdox/BD-Extension) by Andrew (pb_ozai), MIT licensed

## License

GPL-3.0
