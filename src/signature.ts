import * as vscode from "vscode";
import { FUNCTION_MAP, FuncDoc, METHODS_BY_NAME } from "./data/api";
import { definitionsOf } from "./definitions";
import { enclosingCall, FuncDef } from "./lexical";
import { callLabel, costLine } from "./render";

function signatureFor(label: string, params: string[], doc: string | undefined, paramDocs: Map<string, string>) {
  const info = new vscode.SignatureInformation(label, doc ? new vscode.MarkdownString(doc) : undefined);
  // Parameter labels as [start, end) offsets, so repeated names highlight right.
  let at = label.indexOf("(") + 1;
  info.parameters = params.map((p) => {
    const start = label.indexOf(p, at);
    at = start + p.length;
    return new vscode.ParameterInformation([start, at], paramDocs.get(p));
  });
  return info;
}

function catalogSignatures(doc: FuncDoc): vscode.SignatureInformation[] {
  const paramDocs = new Map(
    doc.params.map((p) => [p.name, [p.type, p.optional ? "optional" : undefined].filter(Boolean).join(", ")]),
  );
  const ret = doc.returns ? ` -> ${doc.returns}` : "";
  const text = [doc.summary, costLine(doc)].filter(Boolean).join("\n\n");
  return doc.overloads.map((ov) => signatureFor(callLabel(doc, ov) + ret, ov, text, paramDocs));
}

function userSignature(def: FuncDef): vscode.SignatureInformation {
  const params = def.params.map((p) => (p.default !== undefined ? `${p.name}=${p.default}` : p.name));
  const paramDocs = new Map(def.params.map((p, i) => [params[i], p.default !== undefined ? "optional" : ""]));
  return signatureFor(`${def.name}(${params.join(", ")})`, params, `Defined in this file, line ${def.line + 1}.`, paramDocs);
}

export class BlackdoorSignatureHelpProvider implements vscode.SignatureHelpProvider {
  provideSignatureHelp(
    document: vscode.TextDocument,
    position: vscode.Position,
    _token: vscode.CancellationToken,
    context: vscode.SignatureHelpContext,
  ): vscode.ProviderResult<vscode.SignatureHelp> {
    const prefix = document.lineAt(position.line).text.slice(0, position.character);
    const call = enclosingCall(prefix);
    if (!call) return undefined;

    let signatures: vscode.SignatureInformation[] = [];
    if (call.isMethod) {
      for (const m of METHODS_BY_NAME.get(call.name) ?? []) signatures.push(...catalogSignatures(m));
    } else {
      const user = definitionsOf(document).functions.find((f) => f.name === call.name);
      const api = FUNCTION_MAP.get(call.name);
      if (user) signatures = [userSignature(user)];
      else if (api) signatures = catalogSignatures(api);
    }
    if (!signatures.length) return undefined;

    const help = new vscode.SignatureHelp();
    help.signatures = signatures;
    help.activeParameter = call.argIndex;

    // Keep the overload the user picked while it still fits; otherwise the
    // first one long enough for the argument being typed.
    const fits = (s: vscode.SignatureInformation) => s.parameters.length > call.argIndex;
    const previous = context.activeSignatureHelp?.activeSignature;
    if (previous !== undefined && signatures[previous] && fits(signatures[previous])) {
      help.activeSignature = previous;
    } else {
      const i = signatures.findIndex(fits);
      help.activeSignature = i >= 0 ? i : signatures.length - 1;
    }
    return help;
  }
}
