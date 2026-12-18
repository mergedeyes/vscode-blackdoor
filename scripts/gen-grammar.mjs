#!/usr/bin/env node
// Write the builtin/API function lists in syntaxes/blackdoor.tmLanguage.json
// from the compiled catalog (out/data/api.js), so highlighting and hover docs
// cannot drift apart. Run after `npm run compile`.
//
//   node scripts/gen-grammar.mjs           update the grammar
//   node scripts/gen-grammar.mjs --check   exit 1 if the grammar is out of date

import { readFile, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const GRAMMAR = join(ROOT, "syntaxes", "blackdoor.tmLanguage.json");
const require = createRequire(import.meta.url);
const { FUNCTIONS } = require(join(ROOT, "out", "data", "api.js"));

// Highlight a name as a function only when it is called, and not as a method
// or property (`f.type`, `x.save`), so variables named like the API stay plain.
const callOnly = (names) => `(?<!\\.)\\b(${names.join("|")})\\b(?=\\s*\\()`;

const builtins = FUNCTIONS.filter((f) => f.category === "Language Builtins").map((f) => f.name).sort();
const api = FUNCTIONS.filter((f) => f.category !== "Language Builtins").map((f) => f.name).sort();

const text = await readFile(GRAMMAR, "utf8");
const grammar = JSON.parse(text);
grammar.repository.builtins.match = callOnly(builtins);
grammar.repository.api.match = callOnly(api);
const next = JSON.stringify(grammar, null, 2) + "\n";

if (process.argv.includes("--check")) {
  if (next !== text) {
    console.error("syntaxes/blackdoor.tmLanguage.json is out of date: run `npm run grammar`.");
    process.exit(1);
  }
  console.log(`grammar up to date (${builtins.length} builtins, ${api.length} API functions)`);
} else {
  await writeFile(GRAMMAR, next);
  console.log(`grammar updated (${builtins.length} builtins, ${api.length} API functions)`);
}
