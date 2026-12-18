import * as vscode from "vscode";
import { BlackdoorCompletionProvider } from "./completion";
import { forgetDocument } from "./definitions";
import { BlackdoorHoverProvider } from "./hover";
import { BlackdoorSignatureHelpProvider } from "./signature";
import { BlackdoorSymbolProvider } from "./symbols";

/**
 * The built-in, lexical providers: hover, completion, signature help and
 * outline from the static catalog. Used when the language server is disabled,
 * missing for this platform, or keeps crashing.
 */
export function registerFallbackProviders(): vscode.Disposable {
  const selector: vscode.DocumentSelector = { language: "blackdoor" };
  return vscode.Disposable.from(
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
