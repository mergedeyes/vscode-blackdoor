import * as vscode from "vscode";
import { Definitions, scanDefinitions } from "./lexical";

// One scan per document version, shared by hover, completion, signature help
// and the outline.
const cache = new Map<string, { version: number; defs: Definitions }>();

export function definitionsOf(document: vscode.TextDocument): Definitions {
  const key = document.uri.toString();
  const hit = cache.get(key);
  if (hit && hit.version === document.version) return hit.defs;
  const defs = scanDefinitions(document.getText());
  cache.set(key, { version: document.version, defs });
  return defs;
}

export function forgetDocument(document: vscode.TextDocument): void {
  cache.delete(document.uri.toString());
}
