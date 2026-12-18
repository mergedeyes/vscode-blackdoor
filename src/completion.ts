import * as vscode from "vscode";
import { COLOR_DOC, COLORS, FUNCTIONS, KEYWORDS, METHODS, PROPERTY_INDEX } from "./data/api";
import { definitionsOf } from "./definitions";
import { contextAt } from "./lexical";
import { callLabel, renderColor, renderFunction, renderProperty, userFunctionLabel } from "./render";

const K = vscode.CompletionItemKind;

// The catalog is static, so its items are built once. Each call gets fresh
// copies, because VS Code may mutate items (and we set insertText per call).
let functionItems: vscode.CompletionItem[] | undefined;
let memberItems: vscode.CompletionItem[] | undefined;
let keywordItems: vscode.CompletionItem[] | undefined;

function md(s: string): vscode.MarkdownString {
  return new vscode.MarkdownString(s);
}

function buildFunctionItems(): vscode.CompletionItem[] {
  return FUNCTIONS.map((f) => {
    const item = new vscode.CompletionItem({ label: f.name, description: f.category }, K.Function);
    item.detail = callLabel(f, f.overloads[f.overloads.length - 1]) + (f.returns ? ` -> ${f.returns}` : "");
    item.documentation = md(renderFunction(f));
    return item;
  });
}

function buildMemberItems(): vscode.CompletionItem[] {
  const items: vscode.CompletionItem[] = [];
  // Methods: one item per name, documenting every receiver type it exists on.
  const byName = new Map<string, typeof METHODS>();
  for (const m of METHODS) byName.set(m.name, [...(byName.get(m.name) ?? []), m]);
  for (const [name, docs] of byName) {
    const item = new vscode.CompletionItem(
      { label: name, description: docs.map((d) => d.category).join(" / ") },
      K.Method,
    );
    item.detail = docs.map((d) => callLabel(d, d.overloads[d.overloads.length - 1])).join("  |  ");
    item.documentation = md(docs.map(renderFunction).join("\n\n---\n\n"));
    items.push(item);
  }
  // Fields of returned objects, matched by name (no type inference).
  for (const [name, info] of PROPERTY_INDEX) {
    if (byName.has(name)) continue;
    const item = new vscode.CompletionItem({ label: name, description: info.type }, K.Field);
    item.documentation = md(renderProperty(name, info));
    item.sortText = `~${name}`; // after methods
    items.push(item);
  }
  return items;
}

function buildKeywordItems(): vscode.CompletionItem[] {
  const items = KEYWORDS.map((k) => {
    const isConst = k.name === "true" || k.name === "false" || k.name === "none";
    const item = new vscode.CompletionItem(k.name, isConst ? K.Constant : K.Keyword);
    item.documentation = md(k.description);
    return item;
  });
  const color = new vscode.CompletionItem("Color", K.Enum);
  color.documentation = md(COLOR_DOC);
  items.push(color);
  return items;
}

const copy = (item: vscode.CompletionItem): vscode.CompletionItem =>
  Object.assign(Object.create(Object.getPrototypeOf(item)), item);
const labelOf = (item: vscode.CompletionItem): string =>
  typeof item.label === "string" ? item.label : item.label.label;

export class BlackdoorCompletionProvider implements vscode.CompletionItemProvider {
  provideCompletionItems(
    document: vscode.TextDocument,
    position: vscode.Position,
  ): vscode.ProviderResult<vscode.CompletionItem[]> {
    const line = document.lineAt(position.line).text;
    const prefix = line.slice(0, position.character);
    if (contextAt(line, position.character) !== "code") return undefined;

    // After "Color.": the named colors.
    if (/\bColor\s*\.\s*\w*$/.test(prefix)) {
      return COLORS.map((c) => {
        const item = new vscode.CompletionItem(c, K.EnumMember);
        item.documentation = md(renderColor(c));
        return item;
      });
    }

    // After any other ".": methods and known fields.
    if (/\.\s*\w*$/.test(prefix)) {
      if (/\d\.\s*\d*$/.test(prefix)) return undefined; // typing a number like 0.5
      memberItems ??= buildMemberItems();
      return memberItems.map(copy);
    }

    // Naming a new function or variable: nothing useful to offer.
    if (/\b(func|var)\s+\w*$/.test(prefix)) return undefined;

    functionItems ??= buildFunctionItems();
    keywordItems ??= buildKeywordItems();

    // Add "()" after API functions unless a "(" already follows the word.
    const rest = line.slice(position.character).replace(/^\w*/, "");
    const addParens = !/^\s*\(/.test(rest);
    const parameterHints = { title: "Parameter hints", command: "editor.action.triggerParameterHints" };

    // A `func` in this script replaces the catalog entry of the same name.
    const defs = definitionsOf(document);
    const own = new Set(defs.functions.map((f) => f.name));
    const items: vscode.CompletionItem[] = [];
    for (const base of functionItems) {
      const name = labelOf(base);
      if (own.has(name)) continue;
      const item = copy(base);
      if (addParens) {
        item.insertText = new vscode.SnippetString(`${name}($0)`);
        item.command = parameterHints;
      }
      items.push(item);
    }
    items.push(...keywordItems.map(copy));

    // The script's own functions and variables. User functions are often
    // passed by name (daemon_listen callbacks), so no parentheses for them.
    const taken = new Set(items.map(labelOf));
    for (const f of defs.functions) {
      const item = new vscode.CompletionItem({ label: f.name, description: "this file" }, K.Function);
      item.detail = `func ${userFunctionLabel(f)}`;
      item.sortText = `!${f.name}`; // before the catalog
      items.push(item);
      taken.add(f.name);
    }
    for (const v of defs.variables) {
      if (taken.has(v.name) || v.line === position.line) continue;
      const item = new vscode.CompletionItem(v.name, K.Variable);
      item.sortText = `!${v.name}`;
      items.push(item);
    }
    return items;
  }
}
