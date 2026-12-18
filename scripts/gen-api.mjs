#!/usr/bin/env node
// Build src/data/api.generated.ts from the cached docs in docs-cache/v2/.
//
//   node scripts/fetch-docs.mjs   (once, or when the game updates)
//   node scripts/gen-api.mjs
//
// Only facts are extracted: names, call shapes, parameter types, tick cost,
// the tool a function needs, its category and docs URL. Descriptions are
// written by hand in src/data/api.ts, and the compiler rejects a function
// that has none (SUMMARIES is a Record<ApiName, string>).

import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const CACHE = join(ROOT, "docs-cache", "v2");
const OUT = join(ROOT, "src", "data", "api.generated.ts");
const BASE = "https://blackdoor.tools/docs/2";

// Corrections where a docs page alone is ambiguous or incomplete. Keep short,
// and say where the correction comes from.
const OVERRIDES = {
  // Index says "get_args(...)"; the Language page and the example call it bare.
  get_args: { overloads: [[]] },
  // Index says "parse_target(...)"; it takes the target string to split.
  parse_target: { overloads: [["target"]], types: { target: "string" } },
  // Language page: "round(n) / round(n, places)".
  round: { overloads: [["value"], ["value", "places"]], types: { value: "number", places: "number" } },
  // The parameter table documents an unnamed optional third argument
  // ("An id_rsa path or password, when authenticating inline").
  connect: { unnamed: { 3: "credential" } },
  // Script Panels page: "ui_progress(none) closes it", a shape the index omits.
  ui_progress: { overloads: [["title", "value"], ["title", "value", "status"], ["none"]] },
};

const decode = (s) =>
  s
    .replace(/<[^>]+>/g, "")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&middot;/g, "·")
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ")
    .trim();

/** "browse(url) or (url, visible)" -> { name, overloads: [["url"], ["url","visible"]] } */
function parseSignature(sig) {
  const name = sig.slice(0, sig.indexOf("("));
  const overloads = [...sig.matchAll(/\(([^()]*)\)/g)].map((m) =>
    m[1].split(",").map((p) => p.trim()).filter(Boolean),
  );
  return { name, overloads };
}

function parseCost(meta) {
  const cost = /language builtin/.test(meta)
    ? { kind: "builtin" }
    : /free \(does not tick\)/.test(meta)
      ? { kind: "free" }
      : { kind: "ticks", ticks: Number(/extra ticks: (\d+)/.exec(meta)?.[1] ?? 0) };
  const req = /requires (.+?) \(\$(\d+)\)/.exec(meta);
  return { cost, requires: req ? { item: req[1], price: Number(req[2]) } : undefined };
}

/** Parameter table rows -> [{ label, type, description }] */
function parseParamTable(page) {
  const body = /id="parameters".*?<tbody>(.*?)<\/tbody>/s.exec(page)?.[1];
  if (!body) return [];
  return [...body.matchAll(/<tr>(.*?)<\/tr>/gs)].map((row) => {
    const cells = [...row[1].matchAll(/<td>(.*?)<\/td>/gs)].map((c) => decode(c[1]));
    return { label: cells[0], type: cells[1], description: cells[2] ?? "" };
  });
}

/**
 * The literal values a string parameter takes, when its description is
 * nothing but a list of them: `"base64", "hex", "rot13" or "url".` or
 * `Optional - "grid" (default, ...) or "log" (...).` Anything looser (prose
 * that merely quotes an example) yields undefined.
 */
function parseChoices(type, description) {
  if (type !== "string") return undefined;
  let text = description;
  // Drop parenthesized asides, innermost first: "(... log() calls)".
  for (let prev = ""; prev !== text; ) [prev, text] = [text, text.replace(/\([^()]*\)/g, "")];
  const bare = text
    .replace(/^Optional\s*-\s*/i, "")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/\s*\.$/, "");
  if (!/^"[^"]+"(?:(?:,| or|, or) "[^"]+")+$/.test(bare)) return undefined;
  return [...bare.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
}

// Literal values in a call shape ("user@host", none) are placeholders, not names.
const isIdent = (s) => /^[A-Za-z_]\w*$/.test(s) && !["none", "true", "false"].includes(s);

async function main() {
  const index = await readFile(join(CACHE, "api.html"), "utf8");
  const entryRe =
    /<div class="fn-entry" data-cat="([^"]*)">\s*<a class="fnsig" href="\/docs\/2\/api\/([^"/]+)\/">([^<]*)<\/a>\s*<div class="desc muted">(.*?)<\/div>\s*<div class="meta">(.*?)<\/div>\s*<\/div>/gs;

  const facts = [];
  for (const [, cat, slug, rawSig, rawDesc, rawMeta] of index.matchAll(entryRe)) {
    const sig = decode(rawSig);
    const desc = decode(rawDesc);
    let { name, overloads } = parseSignature(sig);
    const o = OVERRIDES[name] ?? {};
    const types = { ...(o.types ?? {}) };
    const choices = {};

    const page = await readFile(join(CACHE, "api", `${slug}.html`), "utf8").catch(() => "");
    for (const { label, type, description } of parseParamTable(page)) {
      const unnamed = /^\((\d)(?:st|nd|rd|th), optional\)$/.exec(label);
      if (unnamed) {
        const pos = Number(unnamed[1]);
        const pname = o.unnamed?.[pos] ?? `arg${pos}`;
        const base = overloads.find((ov) => ov.length === pos - 1);
        if (base) overloads.push([...base, pname]);
        types[pname] = type;
        continue;
      }
      for (const n of label.split(",").map((s) => s.trim())) {
        types[n] ??= type;
        choices[n] ??= parseChoices(type, description);
      }
    }
    if (o.overloads) overloads = o.overloads;

    // A parameter is optional when some documented call shape leaves it out.
    // A literal placeholder ("user@host") fills the slot of the parameter named
    // at that position in another shape, so it does not make that one optional.
    const named = overloads.map((ov) =>
      ov.map((p, i) => (isIdent(p) ? p : overloads.map((x) => x[i]).find((q) => q && isIdent(q)))),
    );
    // List parameters in the order of the longest shape, then any stragglers.
    const ordered = [...named].sort((a, b) => b.length - a.length).flat();
    const params = [];
    for (const p of new Set(ordered)) {
      if (!p) continue;
      const optional = named.some((ov) => !ov.includes(p));
      params.push({
        name: p,
        ...(types[p] ? { type: types[p] } : {}),
        ...(optional ? { optional } : {}),
        ...(choices[p] ? { choices: choices[p] } : {}),
      });
    }

    const { cost, requires } = parseCost(decode(rawMeta));
    const alias = /^Alias of (\w+)\(\)/.exec(desc)?.[1];
    facts.push({
      name,
      category: decode(cat),
      overloads,
      params,
      cost,
      ...(requires ? { requires } : {}),
      ...(alias ? { aliasOf: alias } : {}),
      docs: `${BASE}/api/${slug}/`,
    });
  }

  if (facts.length < 100) throw new Error(`only ${facts.length} entries parsed; did the docs layout change?`);
  facts.sort((a, b) => a.name.localeCompare(b.name));

  const out = [
    "// GENERATED by scripts/gen-api.mjs from docs-cache/v2 (https://blackdoor.tools/docs/2/api/).",
    "// Do not edit by hand. To refresh: npm run docs:fetch && npm run docs:gen",
    "//",
    "// Facts only: names, call shapes, parameter types, tick cost, required tool,",
    "// category and docs URL. Descriptions live in api.ts.",
    "",
    "export type ApiCost =",
    '  | { kind: "ticks"; ticks: number } // costs N ticks on top of the per-statement baseline',
    '  | { kind: "free" } // does not tick; callable inside render:',
    '  | { kind: "builtin" }; // language builtin, always available',
    "",
    "export interface ApiParam {",
    "  name: string;",
    "  /** Type as the docs write it: string, number, bool, list, object, connection, ... */",
    "  type?: string;",
    "  /** True when at least one documented call shape leaves this parameter out. */",
    "  optional?: boolean;",
    "  /** The literal strings the docs list for it, e.g. [\"base64\", \"hex\"]. */",
    "  choices?: string[];",
    "}",
    "",
    "export type ApiName =",
    ...facts.map((f, i) => `  | ${JSON.stringify(f.name)}${i === facts.length - 1 ? ";" : ""}`),
    "",
    "export interface ApiFact {",
    "  name: ApiName;",
    "  /** Category tab on the API index, e.g. \"Auth\", \"Script Panels\". */",
    "  category: string;",
    "  /** Every documented call shape, as written (may contain literals like \"user@host\"). */",
    "  overloads: string[][];",
    "  params: ApiParam[];",
    "  cost: ApiCost;",
    "  requires?: { item: string; price: number };",
    "  aliasOf?: ApiName;",
    "  docs: string;",
    "}",
    "",
    "export const API_FACTS: readonly ApiFact[] = [",
    ...facts.map((f) => `  ${JSON.stringify(f)},`),
    "];",
    "",
  ].join("\n");

  await writeFile(OUT, out);
  const byCat = new Set(facts.map((f) => f.category)).size;
  console.log(`src/data/api.generated.ts: ${facts.length} functions in ${byCat} categories`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
