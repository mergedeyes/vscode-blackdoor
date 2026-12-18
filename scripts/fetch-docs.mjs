#!/usr/bin/env node
// Refresh the local copy of the Blackdoor v2 docs in docs-cache/v2/.
//
//   node scripts/fetch-docs.mjs              index, every API page, guide pages
//   node scripts/fetch-docs.mjs connect cd   only these API pages (by URL slug)
//
// The cache is git-ignored: it is the game's documentation, not ours to
// redistribute. scripts/gen-api.mjs reads it to build src/data/api.generated.ts.

import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const BASE = "https://blackdoor.tools/docs/2";
const OUT = join(dirname(fileURLToPath(import.meta.url)), "..", "docs-cache", "v2");
const DELAY_MS = 250; // be polite: ~165 requests in total

// Guide pages worth keeping next to the API reference. Only "language" feeds
// the generator indirectly (via hand-written docs); the rest is reference.
const PAGES = [
  "language", "parameters", "script-panels", "persistence", "getting-started",
  "hacking", "files-shell", "blackdoor-conf", "extending", "guides",
];

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function get(url) {
  const res = await fetch(url, { headers: { "user-agent": "vscode-blackdoor-docs-sync" } });
  if (!res.ok) throw new Error(`HTTP ${res.status} for ${url}`);
  return res.text();
}

async function save(rel, url) {
  const text = await get(url);
  const file = join(OUT, rel);
  await mkdir(dirname(file), { recursive: true });
  await writeFile(file, text);
  await sleep(DELAY_MS);
  return text;
}

async function main() {
  const only = process.argv.slice(2);
  let slugs = only;

  if (only.length === 0) {
    const index = await save("api.html", `${BASE}/api/`);
    slugs = [...index.matchAll(/class="fnsig" href="\/docs\/2\/api\/([^"/]+)\/"/g)].map((m) => m[1]);
    for (const page of PAGES) await save(`pages/${page}.html`, `${BASE}/${page}/`);
  }

  let failed = 0;
  for (const slug of slugs) {
    try {
      await save(`api/${slug}.html`, `${BASE}/api/${slug}/`);
    } catch (err) {
      failed++;
      console.error(String(err));
    }
  }
  console.log(`docs-cache/v2: ${slugs.length - failed}/${slugs.length} API pages saved`);
  if (failed) process.exit(1);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
