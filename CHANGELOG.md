# Changelog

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
