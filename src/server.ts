import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";

export interface ServerBinary {
  command: string;
  /** Where it came from, for the log. */
  source: "setting" | "bundled" | "development";
}

const EXE = process.platform === "win32" ? "blackdoor-lsp.exe" : "blackdoor-lsp";

function isFile(p: string): boolean {
  try {
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

function expandHome(p: string): string {
  return p === "~" || p.startsWith("~/") || p.startsWith("~\\") ? path.join(os.homedir(), p.slice(1)) : p;
}

/** A zip may drop the executable bit; restore it on a bundled binary. */
function ensureExecutable(p: string): void {
  if (process.platform === "win32") return;
  try {
    fs.accessSync(p, fs.constants.X_OK);
  } catch {
    try {
      fs.chmodSync(p, 0o755);
    } catch {
      // Starting it will fail and report why.
    }
  }
}

/**
 * Finds the `blackdoor-lsp` executable: the `blackdoor.server.path` setting,
 * then the binary bundled in a platform-specific package, then (when running
 * from source) the newest `cargo build` output. Returns an error message when
 * the setting points nowhere, and undefined when there is simply no server.
 */
export function findServer(
  context: vscode.ExtensionContext,
  configured: string,
): ServerBinary | { error: string } | undefined {
  if (configured.trim()) {
    const p = expandHome(configured.trim());
    if (isFile(p)) return { command: p, source: "setting" };
    return { error: `blackdoor.server.path is set to "${configured}", but there is no file there.` };
  }
  const bundled = context.asAbsolutePath(path.join("server", "bin", EXE));
  if (isFile(bundled)) {
    ensureExecutable(bundled);
    return { command: bundled, source: "bundled" };
  }
  if (context.extensionMode !== vscode.ExtensionMode.Production) {
    const built = ["release", "debug"]
      .map((profile) => context.asAbsolutePath(path.join("server", "target", profile, EXE)))
      .filter(isFile)
      .sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
    if (built.length) return { command: built[0], source: "development" };
  }
  return undefined;
}
