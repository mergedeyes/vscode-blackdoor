import * as vscode from "vscode";
import { BlackdoorCompletionProvider } from "./completion";
import { forgetDocument } from "./definitions";
import { BlackdoorHoverProvider } from "./hover";
import { BlackdoorSignatureHelpProvider } from "./signature";
import { BlackdoorSymbolProvider } from "./symbols";

export function activate(context: vscode.ExtensionContext): void {
  const selector: vscode.DocumentSelector = { language: "blackdoor" };
  context.subscriptions.push(
    vscode.languages.registerHoverProvider(selector, new BlackdoorHoverProvider()),
    vscode.languages.registerCompletionItemProvider(selector, new BlackdoorCompletionProvider(), "."),
    vscode.languages.registerSignatureHelpProvider(selector, new BlackdoorSignatureHelpProvider(), {
      triggerCharacters: ["(", ","],
      retriggerCharacters: [")"],
    }),
    vscode.languages.registerDocumentSymbolProvider(selector, new BlackdoorSymbolProvider()),
    vscode.workspace.onDidCloseTextDocument(forgetDocument),
  );
}

export function deactivate(): void {
  // Providers are disposed via context.subscriptions.
}
