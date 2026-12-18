// Markdown for hovers and completion details. No `vscode` import.

import { COLOR_DOC, FuncDoc, KeywordDoc, ParamDoc, PropertyInfo } from "./data/api";
import { FuncDef } from "./lexical";

const code = (s: string) => "```blackdoor\n" + s + "\n```";

/** `name(a, b)` for one call shape; methods get their receiver type as prefix. */
export function callLabel(doc: FuncDoc, overload: string[]): string {
  const receiver = doc.kind === "method" ? `${doc.category}.` : "";
  return `${receiver}${doc.name}(${overload.join(", ")})`;
}

/** One line per documented call shape, with the return type. */
export function signatureLines(doc: FuncDoc): string {
  const ret = doc.returns ? ` -> ${doc.returns}` : "";
  return doc.overloads.map((ov) => callLabel(doc, ov) + ret).join("\n");
}

function paramLine(p: ParamDoc): string {
  const bits = [p.type, p.optional ? "optional" : undefined, p.default ? `default ${p.default}` : undefined]
    .filter(Boolean)
    .join(", ");
  return `- \`${p.name}\`${bits ? ` ${bits}` : ""}`;
}

/** "+3 ticks · requires CryptoKit ($500) · Encryption" */
export function costLine(doc: FuncDoc): string | undefined {
  const parts: string[] = [];
  switch (doc.cost?.kind) {
    case "ticks":
      parts.push(`+${doc.cost.ticks} tick${doc.cost.ticks === 1 ? "" : "s"}`);
      break;
    case "free":
      parts.push("free (does not tick), usable in `render:`");
      break;
    case "builtin":
      parts.push("language builtin, no ticks");
      break;
  }
  if (doc.requires) parts.push(`requires **${doc.requires.item}** ($${doc.requires.price})`);
  if (doc.kind === "function" && doc.category !== "Language Builtins") parts.push(doc.category);
  return parts.length ? parts.join(" · ") : undefined;
}

function returnsBlock(doc: FuncDoc): string | undefined {
  if (!doc.returnProps?.length) return undefined;
  const fields = doc.returnProps.map((p) => `\`${p.name}\` ${p.type}`).join(" · ");
  const what = doc.returns?.startsWith("list") ? "Each item has" : "Fields";
  return `**${what}:** ${fields}`;
}

/** Full hover / completion documentation for a function or method. */
export function renderFunction(doc: FuncDoc): string {
  const out: string[] = [code(signatureLines(doc))];
  if (doc.summary) out.push(doc.summary);
  if (doc.aliasOf) out.push(`_Alias of \`${doc.aliasOf}()\`._`);
  if (doc.params.length) out.push(doc.params.map(paramLine).join("\n"));
  const ret = returnsBlock(doc);
  if (ret) out.push(ret);
  const cost = costLine(doc);
  if (cost) out.push(cost);
  if (doc.docs) out.push(`[Open in Blackdoor docs](${doc.docs})`);
  return out.join("\n\n");
}

/** A method name may exist on several receiver types: show each variant. */
export function renderMethodGroup(docs: FuncDoc[]): string {
  return docs.map(renderFunction).join("\n\n---\n\n");
}

export function renderKeyword(doc: KeywordDoc): string {
  return `**\`${doc.name}\`** keyword\n\n${doc.description}`;
}

export function renderProperty(name: string, info: PropertyInfo): string {
  const out = [code(`${name}: ${info.type}`)];
  if (info.owners.length) {
    const max = 8;
    const names = info.owners
      .slice(0, max)
      .map((o) => `\`${o.name}()\`${o.returns?.startsWith("list") ? " (items)" : ""}`);
    const more = info.owners.length - max;
    if (more > 0) names.push(`${more} more`);
    const list = names.length === 1 ? names[0] : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
    out.push(`Field of the value returned by ${list}.`);
  }
  if (info.isError) {
    out.push(`${info.owners.length ? "Also a field" : "Field"} of the error bound by \`catch e:\`.`);
  }
  return out.join("\n\n");
}

export function renderColor(name?: string): string {
  return `${code(name ? `Color.${name}` : "Color")}\n\n${COLOR_DOC}`;
}

export function userFunctionLabel(def: FuncDef): string {
  const params = def.params.map((p) => (p.default !== undefined ? `${p.name}=${p.default}` : p.name));
  return `${def.name}(${params.join(", ")})`;
}

export function renderUserFunction(def: FuncDef, shadows?: FuncDoc): string {
  const out = [code(`func ${userFunctionLabel(def)}`), `Defined in this file, line ${def.line + 1}.`];
  if (shadows) out.push(`Shadows the built-in \`${shadows.name}()\`.`);
  return out.join("\n\n");
}
