#!/usr/bin/env node
// One version for everything in this repository: package.json's. This writes it
// into the language server, the Zed extension, the Emacs mode and the grammar,
// so `blackdoor-lsp --version` names the release it ships in and the Zed
// extension's version matches its registry entry. Only the version lines are
// edited, so hand-formatted files keep their layout (and their line endings:
// Windows checkouts have CRLF).
//
//   node scripts/version.mjs                  copy package.json's version everywhere
//   node scripts/version.mjs 2.2.0            set a new version (or patch, minor, major),
//                                             and rename CHANGELOG.md's "## Unreleased"
//                                             section to "## 2.2.0"
//   node scripts/version.mjs --check          exit 1 if a file has another version
//
// The Publish workflow runs it with the version given when starting the run.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

// Each pattern: (text before)(the version)(text after). It must match once.
const cargoPackage = /(\[package\][^[]*?\r?\nversion = ")([^"]+)(")/;
const lockEntry = (name) => new RegExp(`(\\[\\[package\\]\\]\\r?\\nname = "${name}"\\r?\\nversion = ")([^"]+)(")`);
const FILES = [
  ["package-lock.json", /(^\{\r?\n {2}"name": "blackdoor",\r?\n {2}"version": ")([^"]+)(")/],
  ["package-lock.json", /("packages": \{\r?\n {4}"": \{\r?\n {6}"name": "blackdoor",\r?\n {6}"version": ")([^"]+)(")/],
  ["server/Cargo.toml", cargoPackage],
  ["server/Cargo.lock", lockEntry("blackdoor-lsp")],
  ["editors/zed/extension.toml", /(^version = ")([^"]+)(")/m],
  ["editors/zed/Cargo.toml", cargoPackage],
  ["editors/zed/Cargo.lock", lockEntry("zed-blackdoor")],
  ["editors/emacs/blackdoor-mode.el", /(^;; Version: )(\S+)()$/m],
  ["tree-sitter-blackdoor/tree-sitter.json", /("metadata": \{\r?\n {4}"version": ")([^"]+)(")/],
];

const read = (file) => readFileSync(join(ROOT, file), "utf8");
const fail = (msg) => {
  console.error(msg);
  process.exit(1);
};
const parse = (v) => v.match(SEMVER).slice(1).map(Number);
const newer = (a, b) => {
  const [x, y] = [parse(a), parse(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
};

/** Finds the one version `re` matches in `text`. */
function find(file, text, re) {
  const all = text.match(new RegExp(re.source, re.flags.includes("g") ? re.flags : re.flags + "g"));
  if (!all || all.length !== 1) fail(`${file}: expected one version line for ${re}, found ${all ? all.length : 0}.`);
  return text.match(re)[2];
}

const PACKAGE_RE = /(^ {2}"version": ")([^"]+)(")/m;
const pkgText = read("package.json");
const current = find("package.json", pkgText, PACKAGE_RE);
if (!SEMVER.test(current)) fail(`package.json: "${current}" is not a major.minor.patch version.`);

const args = process.argv.slice(2);
const check = args.includes("--check");
const wanted = args.find((a) => !a.startsWith("--")) || "";

let version = current;
if (wanted) {
  if (check) fail("--check takes no version.");
  const [major, minor, patch] = parse(current);
  version =
    wanted === "major" ? `${major + 1}.0.0`
    : wanted === "minor" ? `${major}.${minor + 1}.0`
    : wanted === "patch" ? `${major}.${minor}.${patch + 1}`
    : wanted;
  if (!SEMVER.test(version)) fail(`"${wanted}" is not a version like 2.2.0, nor patch, minor or major.`);
  if (version !== current && !newer(version, current)) fail(`${version} is older than the current version, ${current}.`);
}

const writes = new Map(); // file -> new text
const text = (file) => writes.get(file) ?? read(file);
const stale = [];
const set = (file, re) => {
  const t = text(file);
  const old = find(file, t, re);
  if (old === version) return;
  stale.push(`${file}: ${old}`);
  writes.set(file, t.replace(re, `$1${version}$3`));
};

set("package.json", PACKAGE_RE);
for (const [file, re] of FILES) set(file, re);

if (check) {
  if (stale.length) {
    fail(
      `These files don't have package.json's version, ${version}:\n  ${stale.join("\n  ")}\n` +
        "Run `npm run set-version` and commit the result.",
    );
  }
  console.log(`versions match (${version})`);
  process.exit(0);
}

// A new version gets the changes written under "## Unreleased" as its section.
if (version !== current) {
  const log = text("CHANGELOG.md");
  const has = (head) => new RegExp(`^## ${head.replace(/\./g, "\\.")}$`, "m").test(log);
  if (!has(version)) {
    if (!has("Unreleased")) fail(`CHANGELOG.md has neither a "## Unreleased" nor a "## ${version}" section.`);
    writes.set("CHANGELOG.md", log.replace(/^## Unreleased$/m, `## ${version}`));
    stale.push(`CHANGELOG.md: ## Unreleased -> ## ${version}`);
  }
}

for (const [file, t] of writes) writeFileSync(join(ROOT, file), t);
if (stale.length) {
  console.log(`version ${version}:\n  ${stale.join("\n  ")}`);
} else {
  console.log(`every file already has version ${version}`);
}
