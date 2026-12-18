// Copies a built blackdoor-lsp into server/bin/, where the extension and
// `vsce package` look for it.
//   node scripts/stage-server.mjs                 server/target/release/blackdoor-lsp[.exe]
//   node scripts/stage-server.mjs <path-to-binary>
import { chmodSync, copyFileSync, mkdirSync, rmSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const exe = process.platform === "win32" ? "blackdoor-lsp.exe" : "blackdoor-lsp";
const from = process.argv[2] ?? join(root, "server", "target", "release", exe);
const binDir = join(root, "server", "bin");
const name = basename(from).endsWith(".exe") ? "blackdoor-lsp.exe" : "blackdoor-lsp";

rmSync(binDir, { recursive: true, force: true }); // one binary per package
mkdirSync(binDir, { recursive: true });
copyFileSync(from, join(binDir, name));
if (!name.endsWith(".exe")) chmodSync(join(binDir, name), 0o755);
console.log(`staged ${from} -> server/bin/${name}`);
