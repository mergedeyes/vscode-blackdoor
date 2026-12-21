// Documentation catalog for BDScript (Blackdoor language & API, docs v2).
//
// Two layers:
//  - api.generated.ts: facts scraped from https://blackdoor.tools/docs/2/api/
//    (call shapes, parameter types, tick cost, required tool, category, URL).
//    Regenerate with `npm run docs:fetch && npm run docs:gen`.
//  - this file: hand-written one-line summaries, return shapes, the language
//    builtins that are not in the API registry, methods, keywords, colors.
//
// SUMMARIES is a Record<ApiName, string>, so after regenerating, the compiler
// lists every new function that still needs a summary and every one that was
// removed. The grammar's function lists are generated from this catalog too
// (`npm run grammar`).
//
// Return shapes are mostly undocumented in v2. Where the v2 docs name fields
// they are used; otherwise the field lists are carried over from v1 (adapted
// from BD-Extension's builtins.ts, MIT, Andrew / pb_ozai) and may be stale.

import { API_FACTS, ApiCost, ApiName } from "./api.generated";

export type { ApiCost, ApiName };

export interface ParamDoc {
  name: string;
  /** Type as the docs write it: string, number, bool, list, object, connection, ... */
  type?: string;
  optional?: boolean;
  /** Default value, as written in source, when documented. */
  default?: string;
  /** The literal strings the docs list for it, e.g. ["base64", "hex"]. */
  choices?: string[];
}

export interface PropDoc {
  name: string;
  type: string;
}

export interface FuncDoc {
  name: string;
  kind: "function" | "method";
  /** API category ("Auth", "Script Panels", ...), or the receiver type for methods. */
  category: string;
  /** Every documented call shape, as parameter names (or literals like "user@host"). */
  overloads: string[][];
  params: ParamDoc[];
  summary: string;
  returns?: string;
  returnProps?: PropDoc[];
  cost?: ApiCost;
  requires?: { item: string; price: number };
  aliasOf?: string;
  docs?: string;
}

const DOCS = "https://blackdoor.tools/docs/2";

// ---- API summaries (hand-written, one line each) -----------------------------

const SUMMARIES: Record<ApiName, string> = {
  browse: "Load a URL in the browser pane. Pass `visible` = false to load it without showing the pane; `click()`, `fill_form()` and `submit_form()` work either way.",
  brute_web: "Crack a web login progressively, like `crack()`: call until `success` is true.",
  bypass_firewall: "Work through the target's firewall one step per call. Repeat until `firewall_down` is true.",
  cd: "Change directory. `cd(path)` sets the local working directory, `cd(conn, path)` the remote one.",
  ceil: "Round a number up.",
  chip_layer: "One step of firewall bypass that writes nothing to the log.",
  chmod: "Change a remote file's mode, as octal digits (`640`) or a symbolic string (`\"u+x,g-w\"`). Owner or root only.",
  chown: "Change a remote file's owner (root only) and group. Pass `\"\"` to keep either.",
  clear: "Clear the terminal screen.",
  click: "Click a link on the current browser page by its visible text.",
  cmd_inject: "Test a web form for command injection.",
  compare: "Compare two texts, line lists or `db_query()` rows line by line, like the Compare app.",
  connect: "Open an SSH connection and start the trace timer. The port must run ssh. Pass `\"user@host\"` and a password or id_rsa path to log in directly. Check `user`, not just `success`, to know the login worked.",
  crack: "Crack a user's password progressively (root unless `username` is given). Call until `success` is true.",
  daemon_listen: "Register this script as a persistent daemon. `callback` (a one-parameter function in this script) runs each time `event` fires.",
  daemon_output: "Recent output lines from your daemon's latest run on the server at `ip`.",
  daemon_stop: "Remove this script's daemon registration from the connected server.",
  daemons: "Every daemon you have planted, across all servers this session.",
  db_connect: "Connect to a database server. `success` only means the port answered; check `user` to see whether the login worked.",
  db_query: "Run a simple SELECT or UPDATE against a table.",
  db_tables: "List the tables the connected database user can read.",
  decode: "Decode base64, hex, rot13 or url text. Encoded parts inside a longer text are decoded in place.",
  decrypt: "Decrypt a remote file progressively. `method` overrides the detected encryption.",
  delete_file: "Delete a remote file (not a directory: use `rm_dir()`). Deleting logs is noisier.",
  deposit: "Cash in what `mine()` has earned on the current server and clear its ledger.",
  detect: "Guess what kind of text this is: `\"base64\"`, `\"hex\"`, `\"url\"`, `\"md5\"`, `\"sha1\"`, `\"sha256\"`, or none.",
  detect_encryption: "Check whether a remote file is encrypted, and how (`\"xor\"`, `\"aes\"`, `\"base64\"`, ...).",
  disconnect: "Close a connection.",
  download: "Download a remote file to ~/downloads/.",
  emit_event: "Fire a named event on the connected server now. Jobs and daemons listening for it react as if it fired on its own.",
  encode: "Encode text as base64, hex, rot13 or url.",
  exit: "Stop the script cleanly, from any nesting depth.",
  exploit_vuln: "Work on the current vulnerability; usually takes several calls. `exploited` is true on the call that finishes it.",
  extract_credentials: "Pull password, key and token patterns out of a text.",
  extract_emails: "Pull every email address out of a text.",
  extract_ips: "Pull every IPv4 address out of a text.",
  extract_urls: "Pull every http/https URL out of a text.",
  fast_bypass: "Firewall bypass with more progress per call than `bypass_firewall()`.",
  file_size: "Size of a remote file in bytes.",
  file_type: "Extension/type of a remote file (`\"db\"`, `\"csv\"`, `\"enc\"`, ...), to decide what is worth downloading.",
  fill_form: "Fill a form field on the current browser page.",
  find_forms: "Parse the forms out of an HTML string.",
  find_links: "Parse the links out of an HTML string.",
  floor: "Round a number down.",
  ftp_anon: "Check whether a server allows anonymous FTP. No connection needed.",
  ftp_connect: "Open an FTP session. Logs in anonymously when the server allows it; otherwise pass `\"user@host\"` and a password, or crack the user first.",
  ftp_get: "Download a file over FTP.",
  ftp_list: "List a directory over FTP.",
  ftp_put: "Upload a local file to the FTP server.",
  get_args: "Every argument the script was called with, as a list, including ones without a `# @param`.",
  get_click: "The oldest unread click on the script panel, or none. Keys queued ahead of it stay queued.",
  get_cpu: "Combined CPU load of your running processes (0-100).",
  get_cwd: "Directory set by `cd()`: the local one, or the remote one with `conn`.",
  get_detection: "Current detection (noise) level (0-100).",
  get_event: "The oldest unread input event on the script panel, click or key, or none. Poll once per loop.",
  get_event_payload: "In a daemon's dispatched run, the payload of the event that triggered it; `{}` otherwise.",
  get_hostname: "Hostname of the connected server, or `\"\"` when not connected.",
  get_key: "The oldest unread key press on the script panel (it needs focus), or none. Clicks queued ahead of it stay queued.",
  get_my_ip: "Your current exit IP, which changes as you pivot through proxies.",
  get_noise: "Current detection (noise) level (0-100).",
  get_param: "Read a script parameter declared with `# @param`. The fallback only applies when no `@param` line exists for that name.",
  get_security: "Security level of the connected server (0.0-1.0).",
  get_target: "The current mission target.",
  get_time: "Seconds left before the trace completes.",
  get_trace_time: "Seconds left before the trace completes.",
  get_unix_time: "Real wall-clock time in seconds since the Unix epoch (unrelated to trace time).",
  get_users: "List the user names on the connected server.",
  grab_hash: "Get a user's salted password hash.",
  hash: "md5, sha1 or sha256 of a text, as lowercase hex.",
  hash_distance: "How different two hashes are; 0 means identical.",
  hash_string: "Hash a string with a salt at a given security (0-1, default 0). Returns hex.",
  ids_status: "IDS watch level on the connection: `\"quiet\"`, `\"flagged\"` or `\"active\"`. Scrubbing logs or disconnecting stops it climbing.",
  is_honeypot: "Check whether a server is a honeypot. Not always right.",
  list_daemons: "Every daemon on the connected server, yours or not.",
  list_files: "List a remote directory.",
  list_jobs: "List the background jobs on the connected server.",
  local_cp: "Copy a local file.",
  local_crack: "Crack a user from inside the connected server. Quieter than `crack()`.",
  local_decrypt: "Decrypt a file already in ~/downloads. No connection, no noise.",
  local_mkdir: "Create a local directory.",
  local_mv: "Move or rename a local file.",
  local_rm: "Delete a local file.",
  mine: "Mine on the current server, from a Passive Income Daemon's callback. `completed` is true on the call that finishes a chunk.",
  my_files: "List local files and folders at `path` (default /home), one level deep.",
  netcat: "Connect to a challenge port. Returns a task to solve within a time window.",
  netcat_send: "Answer the challenge from `netcat()`. One try; a right answer opens the server's filtered ports.",
  open_panel: "Claim a script panel and move this script to the background. `mode` is `\"grid\"` (default, the `term_*` API) or `\"log\"`.",
  pair_recv: "The oldest unread line or file from your partner on a two-player job, or none.",
  pair_send: "Send a line to your partner on a two-player job. Returns false on failure.",
  parse_target: "Split a target string such as `\"user@host\"` into its parts.",
  pivot: "Route your next connections through the connected server. Do it before connecting to the trace target; it disconnects you.",
  pivot_clear: "Clear the whole proxy chain.",
  probe_firewall: "Check a target's firewall.",
  probe_layer: "Low-level firewall probe that also reports progress on the current layer.",
  probe_vuln: "Look at the next vulnerability without exploiting it. Probing first speeds up `exploit_vuln()`.",
  pvp_alarm: "In a daemon on your own PvP box: raise the alarm on whoever set it off. Returns false elsewhere.",
  raise: "Stop with an error that `try`/`catch` can catch.",
  rand_int: "Random whole number between `min` and `max`, inclusive.",
  random_char: "Replace the character at `pos` with a random printable ASCII character.",
  read_file: "Read a remote file. Encrypted content comes back as `\"[ENCRYPTED DATA]\"`.",
  read_local: "Read a local file.",
  remote_run: "Run an uploaded .bd script as a background process on the server. Returns false if it cannot start.",
  remote_running: "Whether a script started with `remote_run()` is still running.",
  reset_crack: "Testing helper: forget that a user was cracked. Leaves ~/.ssh/credentials alone.",
  resolve_hostname: "Resolve a hostname through /etc/hosts, or none.",
  rm_dir: "Delete a remote directory and everything in it.",
  round: "Round to the nearest whole number (halves away from zero), or keep `places` decimals: `round(10 / 3, 2)` is 3.33.",
  save: "Save data to a local file.",
  scan: "Check whether a port is open on an IP. `reachable` is false when the host itself did not answer.",
  scan_local: "Like `scan_network()`, but reads your own local files.",
  scan_network: "Find servers the connected server links to (hosts, known_hosts, SSH config, bash history).",
  scrub_log: "Remove every line containing `ip` from a remote log file.",
  server_specs: "The connected server's specs, such as `cpu_ticks`, `max_daemons` and `ram_slots`.",
  set_char: "Return a copy of the string with the character at `pos` replaced.",
  sleep: "Wait. Lowers noise a little.",
  smtp_connect: "Connect to a mail server on port 25. Sending needs no login.",
  smtp_login: "Log in to a mailbox. Needed before `smtp_read()` for that user.",
  smtp_read: "Read a mailbox (after `smtp_login()`).",
  smtp_send: "Send an email. `from` is not checked, so it can be spoofed.",
  sqli: "Test a web form for SQL injection. The default payload dumps the whole table; a row filter or column list leaks less and is quieter.",
  stat: "A remote file's mode, permissions, owner, group and size. Reading the file is not required, only reaching it.",
  store: "Add a server to the Network tab.",
  stored: "Everything in the Network tab.",
  su: "Switch user on the connected server.",
  submit_form: "Submit the form on the current browser page.",
  term_bg: "Fill the whole panel background with a color. Survives `term_clear()`.",
  term_box: "Draw a box outline. `style` picks the border characters, including an ASCII set for fonts without box-drawing glyphs.",
  term_clear: "Clear the panel, move the cursor to (0, 0) and drop all click zones.",
  term_clear_rect: "Blank the characters in a rectangle. Click zones stay.",
  term_click_zone: "Make a rectangle clickable: clicks inside it report `id` as `zone_id`. Draws nothing; redeclare after `term_clear()`.",
  term_color: "Set the colors for later `term_write`/`term_box`/`term_hline`/`term_vline` calls. Takes `Color.*` or `\"#hex\"`.",
  term_cursor: "Show or hide the panel cursor.",
  term_fill: "Fill a rectangle's background with a color.",
  term_hline: "Draw a horizontal line (same styles as `term_box()`).",
  term_move: "Move the panel cursor.",
  term_scale: "Font size multiplier (0.5-4.0) for later `term_write()` calls. Survives `term_clear()`.",
  term_size: "Current size of the script panel. Re-check after input polls if the layout may have changed.",
  term_vline: "Draw a vertical line (same styles as `term_box()`).",
  term_write: "Write text at the cursor. Wraps at the right edge and stops at the bottom (no scrolling).",
  to_char: "Character for a byte value (0-255).",
  to_code: "Byte value of a character. Inverse of `to_char()`.",
  touch: "Create an empty remote file if it does not exist yet.",
  touch_local: "Create an empty local file if it does not exist yet.",
  traces: "Active traces and servers still cooling down.",
  ui_form: "Show a form window and wait. Returns the entered values as strings (`{name: value}`), or none if cancelled.",
  ui_list: "Show a pick list and wait. Returns the chosen item (a list of them with `multi`), or none if cancelled.",
  ui_progress: "Open or update the progress window (`value` 0.0-1.0). `ui_progress(none)` closes it. Never waits.",
  unstore: "Remove a server from the Network tab.",
  upload: "Upload a local file to the connected server.",
  wget: "Fetch a URL over HTTP, no `connect()` needed. Credentials apply to this request only.",
  whoami: "Your user name on the connected server, or your account name when not connected.",
  whois: "Registry lookup for any IP: owner and faction. No connection needed.",
  write_file: "Write content to a remote file.",
  write_local: "Save data to a local file.",
};

// ---- Return shapes -----------------------------------------------------------

type Fields = [string, string][];
interface Ret {
  type: string;
  props?: Fields;
}

const F = {
  chip: [["success", "bool"], ["layers_remaining", "number"], ["progress", "number"], ["layer_breached", "bool"], ["firewall_down", "bool"]],
  firewall: [["active", "bool"], ["layers", "number"], ["layers_remaining", "number"]],
  vuln: [
    ["found", "bool"], ["success", "bool"], ["exploited", "bool"], ["progress", "number"],
    ["vuln_type", "string"], ["description", "string"], ["severity", "string"],
    ["security_reduction", "number"], ["new_security", "number"], ["tip", "string"],
  ],
  page: [["success", "bool"], ["html", "string"]],
  crack: [["success", "bool"], ["progress", "number"], ["hint", "string"], ["password", "string"]],
  decrypt: [
    ["success", "bool"], ["progress", "number"], ["content", "string"],
    ["already_decrypted", "bool"], ["attempts", "number"], ["method_hint", "string"],
  ],
  click: [["type", "string"], ["row", "number"], ["col", "number"], ["button", "string"], ["zone_id", "string"]],
  // GET /api/connection-schema of the game's local API: what connect() and su() return.
  connection: [
    ["id", "number"], ["success", "bool"], ["user", "string"], ["banner", "string"],
    ["hostname", "string"], ["os", "string"], ["target", "string"], ["trace_time", "number"],
  ],
  key: [["type", "string"], ["key", "string"], ["unicode", "string"]],
} satisfies Record<string, Fields>;

const obj = (props: Fields, type = "object"): Ret => ({ type, props });
const t = (type: string): Ret => ({ type });

const RETURNS: Partial<Record<ApiName, Ret>> = {
  browse: obj(F.page),
  brute_web: obj(F.crack),
  bypass_firewall: obj(F.chip),
  ceil: t("number"),
  chip_layer: obj(F.chip),
  cmd_inject: obj([["success", "bool"], ["output", "string"], ["error", "string"]]),
  compare: obj([
    ["changed", "number"], ["only_first", "number"], ["only_second", "number"],
    ["same", "number"], ["line_by_line", "bool"], ["lines", "list"],
  ]),
  connect: obj(F.connection),
  crack: obj([
    ...F.crack, ["attempts", "number"], ["difficulty", "string"],
    ["pvp_crack", "bool"], ["password_changed", "bool"],
  ]),
  daemon_output: t("list[string]"),
  daemon_stop: t("bool"),
  daemons: t("list[object]"),
  db_connect: obj([["success", "bool"], ["user", "string"]]),
  db_tables: t("list[string]"),
  decode: t("string"),
  decrypt: obj(F.decrypt),
  delete_file: t("bool"),
  detect: t("string or none"),
  detect_encryption: obj([["encrypted", "bool"], ["type", "string"], ["error", "string"]]),
  download: obj([
    ["success", "bool"], ["path", "string"], ["size", "number"], ["local_path", "string"],
    ["owner", "string"], ["error", "string"], ["race_locked", "bool"],
  ]),
  emit_event: obj([["fired", "bool"], ["jobs_run", "number"], ["capped", "bool"]]),
  encode: t("string"),
  exploit_vuln: obj(F.vuln),
  extract_credentials: t("list[string]"),
  extract_emails: t("list[string]"),
  extract_ips: t("list[string]"),
  extract_urls: t("list[string]"),
  fast_bypass: obj(F.chip),
  file_size: t("number"),
  file_type: t("string"),
  fill_form: t("bool"),
  find_forms: obj([["action", "string"], ["fields", "list"]], "list[object]"),
  find_links: obj([["text", "string"], ["href", "string"]], "list[object]"),
  floor: t("number"),
  ftp_anon: t("bool"),
  ftp_connect: obj([["anon", "bool"]]),
  ftp_get: obj([["local_path", "string"]]),
  ftp_list: t("list"),
  get_args: t("list[string]"),
  get_click: obj(F.click, "object or none"),
  get_cpu: t("number"),
  get_cwd: t("string"),
  get_detection: t("number"),
  get_event: obj([...F.click, ["key", "string"], ["unicode", "string"]], "object or none"),
  get_event_payload: t("object"),
  get_hostname: t("string"),
  get_key: obj(F.key, "object or none"),
  get_my_ip: t("string"),
  get_noise: t("number"),
  get_security: t("number"),
  get_target: obj([["ip", "string"], ["hostname", "string"]]),
  get_time: t("number"),
  get_trace_time: t("number"),
  get_unix_time: t("number"),
  get_users: t("list"),
  grab_hash: obj([["hash", "string"], ["salt", "string"], ["security", "number"]]),
  hash: t("string"),
  hash_distance: t("number"),
  hash_string: t("string"),
  ids_status: t("string"),
  is_honeypot: t("bool"),
  list_daemons: t("list[object]"),
  list_files: obj([
    ["name", "string"], ["path", "string"], ["type", "string"], ["size", "number"],
    ["owner", "string"], ["group", "string"], ["mode", "number"],
  ], "list[object]"),
  list_jobs: obj([["name", "string"], ["listens_for", "string"], ["status", "string"]], "list[object]"),
  local_cp: t("bool"),
  local_crack: obj(F.crack),
  local_decrypt: obj([["success", "bool"], ["progress", "number"], ["content", "string"], ["local_path", "string"]]),
  local_mkdir: t("bool"),
  local_mv: t("bool"),
  local_rm: t("bool"),
  mine: obj([["completed", "bool"]]),
  my_files: obj([["name", "string"], ["path", "string"], ["type", "string"], ["size", "number"]], "list[object]"),
  netcat: obj([["task", "string"], ["window_seconds", "number"], ["retry_seconds", "number"]]),
  open_panel: obj([["success", "bool"]]),
  pair_recv: obj([["from", "string"], ["text", "string"], ["file", "string"], ["at", "number"]], "object or none"),
  pair_send: t("bool"),
  parse_target: obj([["user", "string"], ["host", "string"]]),
  pivot: t("bool"),
  probe_firewall: obj(F.firewall),
  probe_layer: obj([...F.firewall, ["progress", "number"]]),
  probe_vuln: obj(F.vuln),
  pvp_alarm: t("bool"),
  rand_int: t("number"),
  random_char: t("string"),
  read_file: obj([
    ["success", "bool"], ["content", "string"], ["size", "number"], ["owner", "string"],
    ["encrypted", "bool"], ["encryption_type", "string"], ["race_locked", "bool"],
    ["last_modified", "string"], ["error", "string"],
  ]),
  read_local: t("string"),
  remote_run: t("bool"),
  remote_running: t("bool"),
  resolve_hostname: t("string or none"),
  rm_dir: t("bool"),
  round: t("number"),
  scan: obj([
    ["open", "bool"], ["reachable", "bool"], ["service", "string"], ["version", "string"],
    ["banner", "string"], ["response_time", "number"], ["filtered", "bool"],
  ]),
  scan_local: t("list"),
  scan_network: t("list"),
  scrub_log: obj([["removed", "number"], ["remaining", "number"]]),
  server_specs: obj([["cpu_ticks", "number"], ["max_daemons", "number"], ["ram_slots", "number"]]),
  set_char: t("string"),
  smtp_connect: obj([["id", "number"], ["success", "bool"], ["banner", "string"]]),
  smtp_login: t("bool"),
  smtp_read: obj([["from", "string"], ["subject", "string"], ["body", "string"]], "list[object]"),
  smtp_send: t("bool"),
  sqli: obj([["success", "bool"], ["data", "string"], ["error", "string"]]),
  stat: obj([
    ["path", "string"], ["type", "string"], ["size", "number"], ["mode", "number"],
    ["perms", "string"], ["owner", "string"], ["group", "string"],
    ["author", "string"], ["made_at", "number"], ["touched_at", "number"],
  ]),
  stored: obj([["ip", "string"]], "list[object]"),
  su: obj(F.connection),
  submit_form: obj([...F.page, ["sqli_success", "bool"], ["sqli_data", "string"]]),
  term_size: t("object"),
  to_char: t("string"),
  to_code: t("number"),
  traces: obj([
    ["ip", "string"], ["hostname", "string"], ["status", "string"],
    ["remaining", "number"], ["total", "number"],
  ], "list[object]"),
  ui_form: t("object or none"),
  ui_list: t("any"),
  upload: t("bool"),
  wget: obj([
    ["success", "bool"], ["path", "string"], ["size", "number"],
    ["local_path", "string"], ["error", "string"],
  ]),
  whoami: t("string"),
  whois: obj([["owner", "string"], ["faction_id", "string"], ["hosted_by", "string"], ["hosted_by_id", "string"]]),
  write_file: t("bool"),
};

// ---- Language builtins that are not in the API registry ----------------------

const LANGUAGE = `${DOCS}/language/`;

function builtin(
  name: string,
  overloads: string[][],
  params: ParamDoc[],
  summary: string,
  returns?: string,
): FuncDoc {
  return {
    name, kind: "function", category: "Language Builtins", overloads, params, summary,
    returns, cost: { kind: "builtin" }, docs: LANGUAGE,
  };
}

const LANGUAGE_BUILTINS: FuncDoc[] = [
  // The language page lists only log(msg); the in-game API quick reference
  // also documents log("msg", Color.red).
  builtin("log", [["msg"], ["msg", "color"]], [
    { name: "msg", type: "any" },
    { name: "color", type: "Color", optional: true },
  ], "Print a line to the terminal, or to the process log when running in the background. Pass a `Color.*` to print it in that color.", "none"),
  builtin("range", [["end"], ["start", "end"], ["start", "end", "step"]], [
    { name: "start", type: "number", optional: true, default: "0" },
    { name: "end", type: "number" },
    { name: "step", type: "number", optional: true, default: "1" },
  ], "A list of numbers: `range(5)`, `range(1, 5)` or `range(0, 10, 2)`.", "list[number]"),
  builtin("len", [["x"]], [{ name: "x", type: "string or list" }], "Length of a list or string.", "number"),
  builtin("str", [["x"]], [{ name: "x", type: "any" }], "Convert a value to a string.", "string"),
  builtin("int", [["x"]], [{ name: "x", type: "number or string" }],
    "Convert a number, or a string holding a whole number such as `\"42\"`, to an int. Other strings (`\"3.7\"`, `\"abc\"`) are an error.", "number"),
  builtin("type", [["x"]], [{ name: "x", type: "any" }],
    "Type name of a value: `\"number\"`, `\"string\"`, `\"bool\"`, `\"none\"`, `\"list\"`, `\"object\"`, `\"function\"` or `\"builtin\"`.", "string"),
  builtin("prompt", [["message"]], [{ name: "message", type: "string" }],
    "Pause a foreground script and read a typed line. Only valid as a statement of its own, not inside a larger expression.", "string"),
];

// ---- Assemble the function catalog -------------------------------------------

function fromFact(f: (typeof API_FACTS)[number]): FuncDoc {
  const ret = RETURNS[f.name];
  return {
    name: f.name,
    kind: "function",
    category: f.category,
    overloads: f.overloads,
    params: f.params,
    summary: SUMMARIES[f.name],
    returns: ret?.type,
    returnProps: ret?.props?.map(([name, type]) => ({ name, type })),
    cost: f.cost,
    requires: f.requires,
    aliasOf: f.aliasOf,
    docs: f.docs,
  };
}

export const FUNCTIONS: FuncDoc[] = [...API_FACTS.map(fromFact), ...LANGUAGE_BUILTINS].sort(
  (a, b) => a.name.localeCompare(b.name),
);

// ---- Methods -------------------------------------------------------------------

function method(
  receiver: "string" | "list" | "object",
  name: string,
  overloads: string[][],
  params: ParamDoc[],
  returns: string,
  summary: string,
): FuncDoc {
  return { name, kind: "method", category: receiver, overloads, params, returns, summary, docs: LANGUAGE };
}

const val: ParamDoc = { name: "value", type: "any" };

export const METHODS: FuncDoc[] = [
  // string (Language page, "String Methods")
  method("string", "lower", [[]], [], "string", "Lowercase copy of the string."),
  method("string", "upper", [[]], [], "string", "Uppercase copy of the string."),
  method("string", "replace", [["old", "new"]], [{ name: "old", type: "string" }, { name: "new", type: "string" }],
    "string", "Copy with every `old` replaced by `new`."),
  method("string", "split", [["sep"]], [{ name: "sep", type: "string" }], "list[string]", "Split at each `sep`."),
  method("string", "contains", [["sub"]], [{ name: "sub", type: "string" }], "bool", "True if `sub` occurs in the string."),
  method("string", "starts_with", [["sub"]], [{ name: "sub", type: "string" }], "bool", "True if the string starts with `sub`."),
  method("string", "ends_with", [["sub"]], [{ name: "sub", type: "string" }], "bool", "True if the string ends with `sub`."),
  method("string", "find", [["sub"]], [{ name: "sub", type: "string" }], "number", "Index of `sub`, or -1 if not found."),
  method("string", "substr", [["start"], ["start", "length"]], [
    { name: "start", type: "number" }, { name: "length", type: "number", optional: true },
  ], "string", "Part of the string: `\"Hello World\".substr(0, 5)` is `\"Hello\"`."),
  method("string", "trim", [[]], [], "string", "Copy without leading and trailing whitespace."),
  method("string", "size", [[]], [], "number", "Length of the string, same as `len(s)`."),

  // list (Language page, "List Methods")
  method("list", "append", [["value"]], [val], "none", "Add `value` to the end."),
  method("list", "pop", [[], ["index"]], [{ name: "index", type: "number", optional: true }], "any",
    "Remove and return the last item (or the one at `index`)."),
  method("list", "insert", [["index", "value"]], [{ name: "index", type: "number" }, val], "none",
    "Insert `value` at `index`, shifting the rest right."),
  method("list", "remove", [["index"]], [{ name: "index", type: "number" }], "none", "Remove the item at `index`."),
  method("list", "contains", [["value"]], [val], "bool", "True if `value` is in the list."),
  method("list", "size", [[]], [], "number", "Number of items, same as `len(l)`."),

  // object (not on the v2 Language page; confirmed by the game's GET /api/methods/object)
  method("object", "keys", [[]], [], "list[string]", "The object's keys."),
  method("object", "values", [[]], [], "list", "The object's values."),
  method("object", "has", [["key"]], [{ name: "key", type: "string" }], "bool", "True if `key` is a key of the object."),
  method("object", "remove", [["key"]], [{ name: "key", type: "string" }], "none", "Remove the key `key` from the object."),
];

// ---- Keywords, constants, colors ----------------------------------------------

export interface KeywordDoc {
  name: string;
  description: string;
}

export const KEYWORDS: KeywordDoc[] = [
  { name: "var", description: "Declare a variable: `var name = value`." },
  { name: "func", description: "Define a function: `func name(a, b=10):`. Parameters may have defaults." },
  { name: "if", description: "Run the indented block when the condition is true." },
  { name: "elif", description: "Checked when the preceding `if`/`elif` was false." },
  { name: "else", description: "Runs when every preceding `if`/`elif` was false." },
  { name: "while", description: "Repeat the block while the condition stays true." },
  { name: "for", description: "Loop over a list: `for item in list:` or `for i in range(10):`." },
  { name: "in", description: "Separates the loop variable from the list in `for x in list:`." },
  { name: "break", description: "Leave the innermost loop." },
  { name: "continue", description: "Skip to the next iteration of the innermost loop." },
  { name: "return", description: "Return from the current function, optionally with a value." },
  { name: "pass", description: "Do nothing. A placeholder where a statement is required." },
  { name: "try", description: "Run a block and catch runtime errors instead of halting: `try:` ... `catch e:`. Works across nested calls." },
  { name: "catch", description: "Handle an error from the `try` block: `catch e:`. `e.message`, `e.line`, `e.column` and `e.suggestion` describe it." },
  {
    name: "render",
    description:
      "`render:` block. Needs an open grid panel (`open_panel()`). Statements inside are free (no ticks), " +
      "but only free API calls (`term_*`, `get_event`, `get_click`, `get_key`, `to_char`, ...) are allowed; " +
      "anything else is a hard error. Shares the surrounding scope.",
  },
  { name: "import", description: "Load another script: `import \"name\"`. Bare names are looked up along `path` in blackdoor.conf." },
  { name: "as", description: "Bind an import to a name." },
  { name: "and", description: "Logical AND." },
  { name: "or", description: "Logical OR." },
  { name: "not", description: "Logical NOT." },
  { name: "true", description: "Boolean literal (`type()` is `\"bool\"`)." },
  { name: "false", description: "Boolean literal (`type()` is `\"bool\"`)." },
  {
    name: "none",
    description: "The absence of a value (like null/None elsewhere). Most API calls return `none` on failure instead of raising.",
  },
];

export const COLORS = ["red", "green", "amber", "cyan", "purple", "white", "muted"] as const;

export const COLOR_DOC =
  "Named panel color for `term_color()`, `term_bg()` and `term_fill()`. " +
  "Those also accept a `\"#hex\"` string.";

/**
 * Event names for `daemon_listen()` / `emit_event()`: the timer plus the
 * structural events the game lists in GET /api/events of its local API, with
 * the payload each one carries. Servers define their own on top (`list_jobs()`
 * shows them), so this list is a starting point, not a whitelist.
 */
export interface EventDoc {
  name: string;
  description: string;
  /** Payload field -> type, as `get_event_payload()` and the daemon callback see it. */
  payload: Record<string, string>;
}

const ev = (name: string, payload: Record<string, string>, description: string): EventDoc => ({ name, description, payload });

export const EVENTS: EventDoc[] = [
  ev("interval", {}, "Wall-clock timer that keeps running while the game is closed. Give the period in seconds as the middle argument: `daemon_listen(\"interval\", 60, callback)`."),
  ev("auth_attempt", { user: "string" }, "Someone logged in to an account on the server: a crack, saved credentials, a key, `su()` or a manual SSH login."),
  ev("ids_status_change", { level: "string", previous: "string" }, "The server's IDS watch level changed (`quiet`, `flagged`, `active`)."),
  ev("trace_started", { seconds: "number" }, "A new trace clock started (not a paused or saved one resuming)."),
  ev("trace_caught", {}, "A trace clock ran out and the player was caught."),
  ev("port_connect", { port: "number" }, "A connection to a port went through, whether or not the login then worked."),
  ev("port_opened", { port: "number" }, "A filtered port became open because a firewall layer came down."),
  ev("port_closed", { port: "number" }, "A `disable_service` job effect closed a port."),
  ev("outbound_contact", { target_ip: "string" }, "The server contacted another server through a `run_remote_command` job effect."),
  ev("firewall_bypassed", {}, "The server's last firewall layer came down."),
  ev("file_created", { path: "string", user: "string" }, "A new file appeared on the server."),
  ev("file_change", { path: "string", user: "string" }, "The player changed an existing file's content."),
  ev("file_deleted", { path: "string", user: "string" }, "The player deleted a file."),
  ev("connection_closed", {}, "A connection to the server closed: by a script, by hand, or because the route to it went away."),
  ev("hash_grabbed", { user: "string" }, "A password hash was taken from the server with `grab_hash()`."),
  ev("remote_run_started", { script_path: "string" }, "A `remote_run()` launch on the server succeeded."),
  ev("process_completed", { script_path: "string" }, "A `remote_run()` script finished on the server. Errors and kills don't fire it."),
  ev("daemon_registered", { event: "string", installed_by: "string" }, "A new daemon was planted on the server."),
  ev("daemon_unregistered", { event: "string", installed_by: "string" }, "A daemon was removed, by `daemon_stop()` or an IDS sweep."),
  ev("daemon_fired", { script_path: "string", event: "string" }, "A planted daemon's trigger fired and its run was queued."),
];

/** Fields of the error bound by `catch e:`. */
export const ERROR_PROPS: PropDoc[] = [
  { name: "message", type: "string" },
  { name: "line", type: "number" },
  { name: "column", type: "number" },
  { name: "suggestion", type: "string" },
];

// ---- Lookup indexes -------------------------------------------------------------

export const FUNCTION_MAP = new Map(FUNCTIONS.map((f) => [f.name, f]));
export const KEYWORD_MAP = new Map(KEYWORDS.map((k) => [k.name, k]));

/** A method name may exist on several receiver types (e.g. `contains`, `size`). */
export const METHODS_BY_NAME = new Map<string, FuncDoc[]>();
for (const m of METHODS) {
  const list = METHODS_BY_NAME.get(m.name);
  if (list) list.push(m);
  else METHODS_BY_NAME.set(m.name, [m]);
}

export interface PropertyInfo {
  type: string;
  /** Functions whose return value (or list items) carry this field. */
  owners: FuncDoc[];
  /** Set when the field belongs to the error bound by `catch e:`. */
  isError?: boolean;
}

/** Field name -> type and owners, so `res.success` can be explained by name alone. */
export const PROPERTY_INDEX = new Map<string, PropertyInfo>();
for (const fn of FUNCTIONS) {
  for (const p of fn.returnProps ?? []) {
    const info = PROPERTY_INDEX.get(p.name);
    if (!info) PROPERTY_INDEX.set(p.name, { type: p.type, owners: [fn] });
    else if (!info.owners.includes(fn)) info.owners.push(fn);
  }
}
for (const p of ERROR_PROPS) {
  const info = PROPERTY_INDEX.get(p.name);
  if (info) info.isError = true;
  else PROPERTY_INDEX.set(p.name, { type: p.type, owners: [], isError: true });
}
