#!/usr/bin/env node
// Compare the catalog (src/data/api.ts, compiled to out/) with the running
// game's own registry, read from its local API. Start Blackdoor first.
// Run via `npm run live:check`; exits 1 when something differs.
//
// Checks: API function names, tick costs and fixed parameter counts
// (/api/functions), string/list/object methods (/api/methods/*), event names
// and payloads (/api/events), what connect()/su() return
// (/api/connection-schema), the catch error's fields (/api/error-schema)
// and the keywords (/api/keywords). The token is never printed.

import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(import.meta.url);
const api = require(join(ROOT, "out", "data", "api.js"));
const { findGame, request } = require(join(ROOT, "out", "gameApi.js"));

const game = await findGame(process.argv[2]);
if (!game) {
  console.error("Blackdoor isn't running, or its api.json wasn't found (pass its path as an argument).");
  process.exit(2);
}
const get = (path) => request(game, "GET", path);
const [version, functions, events, connection, error, keywords, ...methodLists] = await Promise.all([
  get("/api/version"),
  get("/api/functions"),
  get("/api/events"),
  get("/api/connection-schema"),
  get("/api/error-schema"),
  get("/api/keywords"),
  ...["string", "list", "object"].map((k) => get(`/api/methods/${k}`)),
]);
console.log(`game ${version.version}, api.json at ${game.file}`);

const problems = [];
const report = (msg) => problems.push(msg);
const ours = new Map(api.FUNCTIONS.map((f) => [f.name, f]));
const live = new Map(functions.map((f) => [f.name, f]));

// Functions. Language builtins aren't in the registry, and of an alias pair
// (`get_noise` / `get_detection`) the registry lists one name.
const aliasOf = new Map();
for (const f of api.FUNCTIONS) {
  if (!f.aliasOf) continue;
  aliasOf.set(f.name, f.aliasOf);
  aliasOf.set(f.aliasOf, f.name);
}
for (const f of functions) {
  const mine = ours.get(f.name);
  if (!mine) {
    report(`function ${f.name}() is in the game but not in the catalog`);
    continue;
  }
  const ticks = mine.cost?.kind === "ticks" ? mine.cost.ticks : 0;
  if (ticks !== f.extra_tick_cost) report(`${f.name}(): ${f.extra_tick_cost} extra ticks in the game, ${ticks} in the catalog`);
  const arities = [...new Set(mine.overloads.map((o) => o.length))];
  if (f.param_count !== null && (arities.length !== 1 || arities[0] !== f.param_count)) {
    report(`${f.name}(): takes ${f.param_count} arguments in the game, ${arities.join(" or ")} in the catalog`);
  }
}
for (const f of api.FUNCTIONS) {
  const builtin = f.cost?.kind === "builtin" || f.category === "Language Builtins";
  const alias = aliasOf.has(f.name) && live.has(aliasOf.get(f.name));
  if (!live.has(f.name) && !builtin && !alias) report(`function ${f.name}() is in the catalog but not in the game's registry`);
}

// Methods.
["string", "list", "object"].forEach((kind, i) => {
  const mine = new Map(api.METHODS.filter((m) => m.category === kind).map((m) => [m.name, m]));
  for (const m of methodLists[i]) {
    const doc = mine.get(m.name);
    if (!doc) {
      report(`${kind}.${m.name}() is in the game but not in the catalog`);
      continue;
    }
    const required = m.params.filter((p) => !p.endsWith("?")).length;
    const want = [...new Set([required, m.params.length])].sort().join(",");
    const have = [...new Set(doc.overloads.map((o) => o.length))].sort().join(",");
    if (want !== have) report(`${kind}.${m.name}(): takes ${want} arguments in the game, ${have} in the catalog`);
    mine.delete(m.name);
  }
  for (const name of mine.keys()) report(`${kind}.${name}() is in the catalog but not in the game`);
});

// Events ("interval" is a timer, not a structural event).
const ourEvents = new Map(api.EVENTS.map((e) => [e.name, e]));
for (const e of events) {
  const mine = ourEvents.get(e.name);
  if (!mine) report(`event "${e.name}" is in the game but not in the catalog`);
  else if (JSON.stringify(mine.payload) !== JSON.stringify(e.payload)) {
    report(`event "${e.name}": payload ${JSON.stringify(e.payload)} in the game, ${JSON.stringify(mine.payload)} in the catalog`);
  }
  ourEvents.delete(e.name);
}
for (const name of ourEvents.keys()) if (name !== "interval") report(`event "${name}" is in the catalog but not in the game`);

// Shapes.
for (const fn of ["connect", "su"]) {
  const props = Object.fromEntries((ours.get(fn)?.returnProps ?? []).map((p) => [p.name, p.type]));
  const wanted = Object.fromEntries(Object.entries(connection).map(([k, v]) => [k, v.type]));
  const diff = [...new Set([...Object.keys(props), ...Object.keys(wanted)])].filter((k) => props[k] !== wanted[k]);
  if (diff.length) report(`${fn}() result differs from /api/connection-schema in: ${diff.join(", ")}`);
}
const errorFields = Object.fromEntries(Object.entries(error.fields).map(([k, v]) => [k, v.type]));
const ourError = Object.fromEntries(api.ERROR_PROPS.map((p) => [p.name, p.type]));
for (const k of new Set([...Object.keys(errorFields), ...Object.keys(ourError)])) {
  if (errorFields[k] !== ourError[k]) report(`catch error field "${k}": ${errorFields[k] ?? "missing"} in the game, ${ourError[k] ?? "missing"} in the catalog`);
}

// Keywords.
const ourKeywords = new Set(api.KEYWORDS.map((k) => k.name));
for (const k of keywords) if (!ourKeywords.has(k)) report(`keyword "${k}" is in the game but not in the catalog`);

if (problems.length) {
  console.log(`\n${problems.length} difference(s):`);
  for (const p of problems) console.log(`- ${p}`);
  process.exit(1);
}
console.log(`catalog matches the game (${functions.length} functions, ${events.length} events)`);
