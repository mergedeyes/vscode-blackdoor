// Writes out/README.marketplace.md: README.md without its
// <!-- github-only --> ... <!-- /github-only --> blocks (the readme.cards
// card: the Marketplace refuses SVG images from hosts it doesn't trust).
// `vsce package --readme-path out/README.marketplace.md` uses it; it runs as
// part of "vscode:prepublish".
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const readme = readFileSync(join(root, "README.md"), "utf8");
const out = readme.replace(/<!-- github-only[^>]*-->[\s\S]*?<!-- \/github-only -->\n*/g, "");
mkdirSync(join(root, "out"), { recursive: true });
writeFileSync(join(root, "out", "README.marketplace.md"), out);
console.log(`out/README.marketplace.md written (${readme.length - out.length} characters left out)`);
