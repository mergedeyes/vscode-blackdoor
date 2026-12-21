#!/usr/bin/env node
// Zed and Helix fetch the tree-sitter grammar from this repository at a fixed
// commit (`rev` in editors/zed/extension.toml and editors/helix/languages.toml).
// This points both at the last commit that changed tree-sitter-blackdoor/.
// A commit can't name itself, so after a commit that changes the grammar, run
// this and commit the result separately.
//
//   node scripts/tree-sitter-rev.mjs           update the revs
//   node scripts/tree-sitter-rev.mjs --check   exit 1 if a rev is not that commit
//                                              (or the grammar has uncommitted changes)

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const FILES = ["editors/zed/extension.toml", "editors/helix/languages.toml"];
const REV = /\brev = "([0-9a-f]{40})"/;

const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8" }).trim();
const fail = (msg) => {
  console.error(msg);
  process.exit(1);
};

if (git("status", "--porcelain", "--", "tree-sitter-blackdoor")) {
  fail("tree-sitter-blackdoor/ has uncommitted changes: commit them first.");
}
const sha = git("log", "-1", "--format=%H", "--", "tree-sitter-blackdoor");
if (!sha) fail("No commit contains tree-sitter-blackdoor/ yet: commit it first.");

let stale = 0;
for (const file of FILES) {
  const text = readFileSync(join(ROOT, file), "utf8");
  const m = text.match(REV);
  if (!m) fail(`${file} has no rev = "<40 hex digits>" line.`);
  if (m[1] === sha) continue;
  stale++;
  if (process.argv.includes("--check")) {
    console.error(`${file}: rev ${m[1].slice(0, 12)} is not ${sha.slice(0, 12)}, the last commit that changed the grammar.`);
  } else {
    writeFileSync(join(ROOT, file), text.replace(REV, `rev = "${sha}"`));
    console.log(`${file}: rev = ${sha}`);
  }
}

if (process.argv.includes("--check")) {
  if (stale) fail("Run `npm run tree-sitter:rev` and commit the result.");
  console.log(`grammar revs point at ${sha.slice(0, 12)}`);
} else if (!stale) {
  console.log(`grammar revs already point at ${sha.slice(0, 12)}`);
}
