// Client for the game's local API (see https://blackdoor.tools/docs/2/extending/).
// No vscode imports: scripts/check-live.mjs uses it too.
//
// While Blackdoor runs it serves http://127.0.0.1:<port> and writes
// { "port": ..., "token": "..." } to <user data dir>/external/api.json.
// Every request except /openapi.json needs `Authorization: Bearer <token>`.

import { readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export interface Game {
  base: string;
  token: string;
  /** The api.json it came from. */
  file: string;
}

/** Steam app id, for the Windows build running under Proton. */
const STEAM_APP_ID = "4562430";

/** Where api.json may be, most likely first. Godot uses a custom user dir or app_userdata. */
export function apiFileCandidates(): string[] {
  const home = homedir();
  const roots: string[] = [];
  if (process.platform === "win32") {
    roots.push(process.env.APPDATA || join(home, "AppData", "Roaming"));
  } else if (process.platform === "darwin") {
    roots.push(join(home, "Library", "Application Support"));
  } else {
    roots.push(process.env.XDG_DATA_HOME || join(home, ".local", "share"));
    for (const steam of [
      join(home, ".local", "share", "Steam"),
      join(home, ".steam", "steam"),
      join(home, ".var", "app", "com.valvesoftware.Steam", ".local", "share", "Steam"),
    ]) {
      roots.push(join(steam, "steamapps", "compatdata", STEAM_APP_ID, "pfx", "drive_c", "users", "steamuser", "AppData", "Roaming"));
    }
  }
  const files = roots.flatMap((r) => [
    join(r, "Blackdoor", "external", "api.json"),
    join(r, "godot", "app_userdata", "Blackdoor", "external", "api.json"),
    join(r, "Godot", "app_userdata", "Blackdoor", "external", "api.json"),
  ]);
  return [...new Set(files)];
}

function mtime(file: string): number {
  try {
    return statSync(file).mtimeMs;
  } catch {
    return -1;
  }
}

/**
 * Finds the running game: reads each api.json (newest first, or only
 * `override`) and returns the first whose server answers /status.
 */
export async function findGame(override?: string): Promise<Game | undefined> {
  const files = (override ? [override] : apiFileCandidates())
    .map((file) => ({ file, time: mtime(file) }))
    .filter((f) => f.time >= 0)
    .sort((a, b) => b.time - a.time);
  for (const { file } of files) {
    let info: { port?: unknown; token?: unknown };
    try {
      info = JSON.parse(readFileSync(file, "utf8"));
    } catch {
      continue;
    }
    if (typeof info.port !== "number" || typeof info.token !== "string") continue;
    const game: Game = { base: `http://127.0.0.1:${info.port}`, token: info.token, file };
    try {
      const res = await fetch(`${game.base}/status`, {
        headers: { Authorization: `Bearer ${game.token}` },
        signal: AbortSignal.timeout(1500),
      });
      if (res.ok) return game;
    } catch {
      // Not running (or a stale file from an earlier launch).
    }
  }
  return undefined;
}

export async function request<T>(game: Game, method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(game.base + path, {
    method,
    headers: { Authorization: `Bearer ${game.token}`, "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(5000),
  });
  if (!res.ok) throw new Error(`${method} ${path}: HTTP ${res.status}`);
  return (await res.json()) as T;
}

/** A path relative to the in-game /mnt, as the API expects it in the URL. */
function filesUrl(relPath: string): string {
  return "/v1/files/" + relPath.split("/").map(encodeURIComponent).join("/");
}

/**
 * Creates or replaces `/mnt/<relPath>` in the game. Missing folders are
 * created. Throws with the game's reason when it refuses.
 */
export async function writeFile(game: Game, relPath: string, content: string): Promise<void> {
  const res = await request<{ rval?: number; reason?: string }>(game, "POST", filesUrl(relPath), {
    nodeType: "FILE",
    content,
    lastEdit: Math.floor(Date.now() / 1000), // required, but the game stamps its own time
  });
  if (res.rval !== 0) throw new Error(res.reason || `the game refused it (rval ${res.rval})`);
}
