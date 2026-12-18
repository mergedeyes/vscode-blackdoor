import * as path from "node:path";
import * as vscode from "vscode";
import { findGame, writeFile, type Game } from "./gameApi";

let game: Game | undefined;

/** The game found earlier if it still answers, otherwise a fresh search. */
async function connect(): Promise<Game | undefined> {
  const override = vscode.workspace.getConfiguration("blackdoor").get<string>("game.apiFile", "").trim();
  if (game && (!override || game.file === override)) {
    const again = await findGame(game.file);
    if (again) return (game = again);
  }
  game = await findGame(override || undefined);
  return game;
}

/** Inside the game's own mount folder (`.../external/slot_N/mnt/`), which the game already syncs. */
function inMountFolder(uri: vscode.Uri): boolean {
  return uri.scheme === "file" && /[\\/]external[\\/]slot_\d+[\\/]mnt[\\/]/.test(uri.fsPath);
}

/** Where a script goes under /mnt: its path in the workspace folder, or just its name. */
function mntPath(uri: vscode.Uri): string {
  const folder = vscode.workspace.getWorkspaceFolder(uri);
  const rel = folder ? path.relative(folder.uri.fsPath, uri.fsPath) : path.basename(uri.fsPath);
  return rel.split(path.sep).join("/");
}

/**
 * Sends a script to the running game as `/mnt/<path in workspace>`.
 * `quiet` (send on save) reports in the status bar only.
 */
async function send(doc: vscode.TextDocument, log: vscode.LogOutputChannel, quiet: boolean): Promise<void> {
  if (inMountFolder(doc.uri)) {
    if (quiet) return;
    if (doc.isDirty) await doc.save();
    void vscode.window.showInformationMessage(
      "Blackdoor: this script is in the game's mount folder, so saving it is enough. The game picks it up within a couple of seconds.",
    );
    return;
  }
  let rel: string | undefined;
  if (doc.uri.scheme === "file") {
    rel = mntPath(doc.uri);
  } else if (!quiet) {
    rel = await vscode.window.showInputBox({
      title: "Send to Game",
      prompt: "Path under /mnt in the game",
      value: "script.bd",
      validateInput: (v) => (/^[^/\\][^\\]*\.bd$/.test(v) && !v.split("/").includes("..") ? undefined : "A relative path ending in .bd"),
    });
  }
  if (!rel) return;

  const found = await connect();
  if (!found) {
    const msg = "Blackdoor isn't running, or its local API can't be reached.";
    log.warn(`Send to game: ${msg}`);
    if (quiet) vscode.window.setStatusBarMessage(`$(warning) ${msg} Not sent.`, 5000);
    else void vscode.window.showWarningMessage(`Blackdoor: ${msg} Start the game, then try again.`);
    return;
  }
  try {
    await writeFile(found, rel, doc.getText().replace(/\r\n/g, "\n"));
    log.info(`Sent ${doc.uri.fsPath || doc.uri.toString()} to /mnt/${rel}`);
    vscode.window.setStatusBarMessage(`$(check) Sent to /mnt/${rel}`, 4000);
  } catch (err) {
    const reason = err instanceof Error ? err.message : String(err);
    log.error(`Send to game failed for /mnt/${rel}: ${reason}`);
    if (quiet) vscode.window.setStatusBarMessage(`$(error) Not sent to /mnt/${rel}: ${reason}`, 6000);
    else void vscode.window.showErrorMessage(`Blackdoor: couldn't send to /mnt/${rel}: ${reason}`);
  }
}

export function registerGameCommands(log: vscode.LogOutputChannel): vscode.Disposable {
  return vscode.Disposable.from(
    vscode.commands.registerCommand("blackdoor.sendToGame", async (uri?: vscode.Uri) => {
      const target = uri instanceof vscode.Uri ? uri : vscode.window.activeTextEditor?.document.uri;
      if (!target) {
        void vscode.window.showWarningMessage("Blackdoor: open a .bd script to send it to the game.");
        return;
      }
      await send(await vscode.workspace.openTextDocument(target), log, false);
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      if (doc.languageId !== "blackdoor") return;
      if (!vscode.workspace.getConfiguration("blackdoor", doc).get<boolean>("game.sendOnSave", false)) return;
      void send(doc, log, true);
    }),
  );
}
