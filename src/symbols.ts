import * as vscode from "vscode";
import { definitionsOf } from "./definitions";
import { userFunctionLabel } from "./render";

/** Outline / breadcrumbs / Go to Symbol: every `func` and top-level `var`. */
export class BlackdoorSymbolProvider implements vscode.DocumentSymbolProvider {
  provideDocumentSymbols(document: vscode.TextDocument): vscode.DocumentSymbol[] {
    const defs = definitionsOf(document);
    const symbols: vscode.DocumentSymbol[] = [];

    const at = (line: number, name: string) => {
      const text = document.lineAt(line).text;
      const full = document.lineAt(line).range;
      const col = Math.max(0, text.indexOf(name, text.search(/\S/)));
      return { full, name: new vscode.Range(line, col, line, col + name.length) };
    };

    for (const f of defs.functions) {
      const r = at(f.line, f.name);
      symbols.push(
        new vscode.DocumentSymbol(f.name, userFunctionLabel(f), vscode.SymbolKind.Function, r.full, r.name),
      );
    }
    for (const v of defs.variables) {
      if (!v.topLevel) continue;
      const r = at(v.line, v.name);
      symbols.push(new vscode.DocumentSymbol(v.name, "", vscode.SymbolKind.Variable, r.full, r.name));
    }
    return symbols.sort((a, b) => a.range.start.line - b.range.start.line);
  }
}
