// Pure helpers that read BDScript text without a parser. No `vscode` import,
// so they can be tested with plain Node (see scripts/test-lexical.mjs).
//
// BDScript is line-oriented (Python-like blocks, `#` comments, "..." and
// '...' strings), so looking at the current line is enough for hover,
// completion and signature help, and can't get confused by a half-typed file.

/** Where column `col` sits on `line`: in code, inside a string, or in a comment. */
export function contextAt(line: string, col: number): "code" | "string" | "comment" {
  let quote: string | null = null;
  for (let i = 0; i < col && i < line.length; i++) {
    const c = line[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = null;
    } else if (c === '"' || c === "'") {
      quote = c;
    } else if (c === "#") {
      return "comment";
    }
  }
  return quote ? "string" : "code";
}

export type Usage =
  | { kind: "call" } // name(
  | { kind: "method" } // x.name(
  | { kind: "property"; receiver?: string } // x.name
  | { kind: "plain" }; // bare identifier

/** How the word at [start, end) is used, from the characters around it. */
export function classify(line: string, start: number, end: number): Usage {
  const before = line.slice(0, start);
  const dot = /([A-Za-z_]\w*)?\s*\.\s*$/.exec(before);
  const called = /^\s*\(/.test(line.slice(end));
  if (dot && called) return { kind: "method" };
  if (dot) return { kind: "property", receiver: dot[1] };
  if (called) return { kind: "call" };
  return { kind: "plain" };
}

/** True when the line opens a `render:` block. */
export function isRenderLine(line: string): boolean {
  return /^\s*render\s*:/.test(line);
}

// Words that can precede "(" without being a call.
const NOT_CALLS = new Set(["if", "elif", "while", "for", "in", "return", "not", "and", "or", "func"]);

export interface CallSite {
  name: string;
  isMethod: boolean;
  /** Zero-based index of the argument the cursor is in. */
  argIndex: number;
}

/**
 * The innermost unclosed call in `prefix` (the line up to the cursor), e.g.
 * `connect(target, ` -> { name: "connect", argIndex: 1 }. Commas inside nested
 * brackets and strings don't count. Returns undefined in a comment, outside
 * any call, or inside a `func name(...)` definition.
 */
export function enclosingCall(prefix: string): CallSite | undefined {
  interface Frame {
    open: string;
    name?: string;
    isMethod: boolean;
    commas: number;
  }
  const stack: Frame[] = [];
  let quote: string | null = null;

  for (let i = 0; i < prefix.length; i++) {
    const c = prefix[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = null;
      continue;
    }
    if (c === '"' || c === "'") quote = c;
    else if (c === "#") return undefined;
    else if (c === "(" || c === "[" || c === "{") {
      const frame: Frame = { open: c, isMethod: false, commas: 0 };
      if (c === "(") {
        const head = prefix.slice(0, i);
        const m = /([A-Za-z_]\w*)\s*$/.exec(head);
        const isDef = /\bfunc\s+[A-Za-z_]\w*\s*$/.test(head);
        if (m && !NOT_CALLS.has(m[1]) && !isDef) {
          frame.name = m[1];
          frame.isMethod = /\.\s*$/.test(head.slice(0, m.index));
        }
      }
      stack.push(frame);
    } else if (c === ")" || c === "]" || c === "}") {
      stack.pop();
    } else if (c === "," && stack.length) {
      stack[stack.length - 1].commas++;
    }
  }

  // Inside a list/object literal or grouping parens that is itself an
  // argument, help with the call that contains it.
  for (let i = stack.length - 1; i >= 0; i--) {
    const f = stack[i];
    if (f.open === "(" && f.name) return { name: f.name, isMethod: f.isMethod, argIndex: f.commas };
  }
  return undefined;
}

export interface ParamDef {
  name: string;
  default?: string;
}

export interface FuncDef {
  name: string;
  params: ParamDef[];
  /** Zero-based line of the `func` statement. */
  line: number;
}

export interface VarDef {
  name: string;
  line: number;
  /** True for `var` at column 0 (shown in the outline). */
  topLevel: boolean;
}

export interface Definitions {
  functions: FuncDef[];
  variables: VarDef[];
}

/** Split "a, b=10, c=\"x, y\"" into params, respecting quotes and brackets. */
function splitParams(src: string): ParamDef[] {
  const parts: string[] = [];
  let depth = 0;
  let quote: string | null = null;
  let cur = "";
  for (let i = 0; i < src.length; i++) {
    const c = src[i];
    if (quote) {
      if (c === "\\") {
        cur += c + (src[i + 1] ?? "");
        i++;
        continue;
      }
      if (c === quote) quote = null;
    } else if (c === '"' || c === "'") quote = c;
    else if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) depth--;
    else if (c === "," && depth === 0) {
      parts.push(cur);
      cur = "";
      continue;
    }
    cur += c;
  }
  parts.push(cur);
  return parts
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => {
      const eq = p.indexOf("=");
      return eq < 0 ? { name: p } : { name: p.slice(0, eq).trim(), default: p.slice(eq + 1).trim() };
    });
}

/** User-defined functions and variables in a script. */
export function scanDefinitions(text: string): Definitions {
  const functions: FuncDef[] = [];
  const variables: VarDef[] = [];
  const seen = new Set<string>();
  const lines = text.split(/\r?\n/);

  lines.forEach((line, i) => {
    const code = line.slice(0, codeEnd(line));
    const fn = /^\s*func\s+([A-Za-z_]\w*)\s*\((.*)\)\s*:/.exec(code);
    if (fn) {
      functions.push({ name: fn[1], params: splitParams(fn[2]), line: i });
      return;
    }
    const v = /^(\s*)var\s+([A-Za-z_]\w*)/.exec(code);
    const loop = /^\s*for\s+([A-Za-z_]\w*)\s+in\b/.exec(code);
    const caught = /^\s*catch\s+([A-Za-z_]\w*)\s*:/.exec(code);
    const name = v?.[2] ?? loop?.[1] ?? caught?.[1];
    if (name && !seen.has(name)) {
      seen.add(name);
      variables.push({ name, line: i, topLevel: !!v && v[1] === "" });
    }
  });
  return { functions, variables };
}

/** Index where a trailing `#` comment starts (or the line length). */
function codeEnd(line: string): number {
  let quote: string | null = null;
  for (let i = 0; i < line.length; i++) {
    const c = line[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = null;
    } else if (c === '"' || c === "'") quote = c;
    else if (c === "#") return i;
  }
  return line.length;
}
