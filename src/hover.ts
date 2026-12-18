import * as vscode from "vscode";
import { COLORS, FUNCTION_MAP, KEYWORD_MAP, METHODS_BY_NAME, PROPERTY_INDEX } from "./data/api";
import { definitionsOf } from "./definitions";
import { classify, contextAt, isRenderLine, Usage } from "./lexical";
import {
  renderColor,
  renderFunction,
  renderKeyword,
  renderMethodGroup,
  renderProperty,
  renderUserFunction,
} from "./render";

const WORD = /[A-Za-z_][A-Za-z0-9_]*/;
const COLOR_SET = new Set<string>(COLORS);

function hoverFor(document: vscode.TextDocument, line: string, word: string, usage: Usage): string | undefined {
  switch (usage.kind) {
    case "method": {
      const docs = METHODS_BY_NAME.get(word);
      return docs ? renderMethodGroup(docs) : undefined;
    }
    case "property": {
      if (usage.receiver === "Color") return COLOR_SET.has(word) ? renderColor(word) : undefined;
      const info = PROPERTY_INDEX.get(word);
      return info ? renderProperty(word, info) : undefined;
    }
    case "call":
    case "plain": {
      // The script's own `func` wins over a catalog entry of the same name.
      const user = definitionsOf(document).functions.find((f) => f.name === word);
      const api = FUNCTION_MAP.get(word);
      if (user) return renderUserFunction(user, api);
      if (api) return renderFunction(api);
      if (usage.kind === "call") return undefined;
      if (word === "Color") return renderColor();
      if (word === "render") return isRenderLine(line) ? renderKeyword(KEYWORD_MAP.get("render")!) : undefined;
      const kw = KEYWORD_MAP.get(word);
      return kw ? renderKeyword(kw) : undefined;
    }
  }
}

export class BlackdoorHoverProvider implements vscode.HoverProvider {
  provideHover(document: vscode.TextDocument, position: vscode.Position): vscode.ProviderResult<vscode.Hover> {
    const range = document.getWordRangeAtPosition(position, WORD);
    if (!range) return undefined;

    const line = document.lineAt(position.line).text;
    if (contextAt(line, range.start.character) !== "code") return undefined;

    const word = document.getText(range);
    const usage = classify(line, range.start.character, range.end.character);
    const body = hoverFor(document, line, word, usage);
    if (!body) return undefined;

    return new vscode.Hover(new vscode.MarkdownString(body), range);
  }
}
