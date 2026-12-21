import * as vscode from "vscode";
import {
  CloseAction,
  ErrorAction,
  LanguageClient,
  type LanguageClientOptions,
  type ServerOptions,
} from "vscode-languageclient/node";
import { registerFallbackProviders } from "./fallback";
import { registerGameCommands } from "./game";
import { addDefaultColors, checkColors, checkConflict } from "./notices";
import { findServer } from "./server";

let log: vscode.LogOutputChannel;
let client: LanguageClient | undefined;
let fallback: vscode.Disposable | undefined;
/** Language features start with the first .bd document, not at activation. */
let started = false;
/** Serializes start/stop so a restart can't interleave with another. */
let queue: Promise<void> = Promise.resolve();

function serialized(task: () => Promise<void>): Promise<void> {
  queue = queue.then(task, task);
  return queue;
}

export function activate(context: vscode.ExtensionContext): void {
  log = vscode.window.createOutputChannel("Blackdoor", { log: true });
  context.subscriptions.push(
    log,
    vscode.commands.registerCommand("blackdoor.restartServer", () =>
      serialized(async () => {
        await stopFeatures();
        started = true;
        await startFeatures(context);
      }),
    ),
    vscode.commands.registerCommand("blackdoor.addDefaultColors", () => addDefaultColors(context)),
    vscode.commands.registerCommand("blackdoor.showOutput", () => log.show()),
    registerGameCommands(log),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (started && e.affectsConfiguration("blackdoor.server")) {
        void serialized(async () => {
          await stopFeatures();
          await startFeatures(context);
        });
      }
    }),
    vscode.workspace.onDidOpenTextDocument((doc) => onDocument(context, doc)),
    { dispose: () => void stopFeatures() },
  );
  for (const doc of vscode.workspace.textDocuments) onDocument(context, doc);
}

export function deactivate(): Promise<void> {
  return stopFeatures();
}

function onDocument(context: vscode.ExtensionContext, doc: vscode.TextDocument): void {
  if (doc.languageId !== "blackdoor") {
    void checkConflict(context, doc);
    return;
  }
  if (started) return;
  started = true;
  void serialized(() => startFeatures(context));
  void checkColors(context);
}

async function startFeatures(context: vscode.ExtensionContext): Promise<void> {
  const config = vscode.workspace.getConfiguration("blackdoor");
  if (!config.get<boolean>("server.enabled", true)) {
    log.info("blackdoor.server.enabled is off: using the built-in providers (no diagnostics).");
    return useFallback();
  }
  const found = findServer(context, config.get<string>("server.path", ""));
  if (!found) {
    log.info("No blackdoor-lsp binary for this platform: using the built-in providers (no diagnostics).");
    return useFallback();
  }
  if ("error" in found) {
    log.warn(found.error);
    void vscode.window.showWarningMessage(`Blackdoor: ${found.error} Using the built-in providers instead.`);
    return useFallback();
  }

  const serverOptions: ServerOptions = {
    run: { command: found.command },
    debug: { command: found.command, options: { env: { ...process.env, RUST_BACKTRACE: "1" } } },
  };
  const crashes: number[] = [];
  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ language: "blackdoor" }],
    // The server asks for the file events it needs (scripts in the workspace
    // and under blackdoor.importPaths) itself.
    synchronize: { configurationSection: "blackdoor" },
    initializationOptions: {
      tickCostLens: config.get<boolean>("tickCostLens", true),
      importPaths: config.get<string[]>("importPaths", []),
      // The grammar's colors match the game's editor; semantic tokens would
      // recolor names by the theme instead. They are for other editors.
      semanticTokens: false,
    },
    outputChannel: log,
    markdown: { isTrusted: false, supportHtml: false },
    errorHandler: {
      error: (_error, _message, count) => ({ action: (count ?? 0) <= 3 ? ErrorAction.Continue : ErrorAction.Shutdown }),
      closed: () => {
        const now = Date.now();
        crashes.push(now);
        while (crashes.length && now - crashes[0] > 180_000) crashes.shift();
        if (crashes.length <= 4) return { action: CloseAction.Restart };
        // Gave up: switch to the lexical providers so hover etc. keep working.
        void serialized(async () => {
          await stopFeatures();
          useFallback();
        });
        return {
          action: CloseAction.DoNotRestart,
          message:
            "The Blackdoor language server crashed 5 times in 3 minutes, so the built-in providers took over. " +
            "Run “Blackdoor: Restart Language Server” to try again; “Blackdoor: Show Output” has the details.",
        };
      },
    },
  };

  const c = new LanguageClient("blackdoor", "Blackdoor Language Server", serverOptions, clientOptions);
  try {
    await c.start();
    client = c;
    log.info(`Language server running (${found.source}): ${found.command}`);
  } catch (err) {
    const reason = err instanceof Error ? err.message : String(err);
    log.error(`The language server failed to start: ${reason}`);
    void c.dispose().catch(() => undefined);
    useFallback();
    const show = "Show Output";
    const choice = await vscode.window.showErrorMessage(
      `Blackdoor: the language server failed to start (${reason}). Using the built-in providers instead.`,
      show,
    );
    if (choice === show) log.show();
  }
}

function useFallback(): void {
  fallback ??= registerFallbackProviders();
}

async function stopFeatures(): Promise<void> {
  fallback?.dispose();
  fallback = undefined;
  const c = client;
  client = undefined;
  if (c) {
    try {
      await c.stop(2000);
    } catch {
      // Already stopped (for example after it crashed).
    }
    await c.dispose().catch(() => undefined);
  }
}
