import * as vscode from "vscode";

type Rule = { scope?: string | string[]; settings?: unknown };
type Customizations = { textMateRules?: Rule[]; [key: string]: unknown };

const COLORS_SHOWN = "blackdoor.colorsNoticeShown";
const CONFLICT_SHOWN = "blackdoor.conflictNoticeShown";

/** The textMateRules this extension contributes as configurationDefaults. */
function ourRules(context: vscode.ExtensionContext): Rule[] {
  const defaults = context.extension.packageJSON?.contributes?.configurationDefaults;
  return defaults?.["editor.tokenColorCustomizations"]?.textMateRules ?? [];
}

/** A rule that only targets Blackdoor scopes. */
function isOurs(rule: Rule): boolean {
  const scopes = typeof rule?.scope === "string" ? rule.scope.split(",") : rule?.scope;
  return Array.isArray(scopes) && scopes.length > 0 && scopes.every((s) => s.trim().endsWith(".blackdoor"));
}

/**
 * VS Code merges `editor.tokenColorCustomizations` key by key, so a
 * `textMateRules` array in user or workspace settings replaces the one this
 * extension contributes as a default instead of adding to it. So does another
 * extension's default. Theme-scoped rules (`"[Theme Name]": {...}`) merge.
 */
function colorsReplaced(): boolean {
  const i = vscode.workspace.getConfiguration("editor").inspect<Customizations>("tokenColorCustomizations");
  for (const v of [i?.workspaceFolderValue, i?.workspaceValue, i?.globalValue, i?.defaultValue]) {
    if (v && Array.isArray(v.textMateRules)) return !v.textMateRules.some(isOurs);
  }
  return false;
}

/** Merges the default Blackdoor rules into the settings level that wins. */
export async function addDefaultColors(context: vscode.ExtensionContext): Promise<void> {
  const config = vscode.workspace.getConfiguration("editor");
  const i = config.inspect<Customizations>("tokenColorCustomizations");
  const inWorkspace = Array.isArray(i?.workspaceValue?.textMateRules);
  const target = inWorkspace ? vscode.ConfigurationTarget.Workspace : vscode.ConfigurationTarget.Global;
  const current = (inWorkspace ? i?.workspaceValue : i?.globalValue) ?? {};
  const kept = (current.textMateRules ?? []).filter((r) => !isOurs(r));
  await config.update("tokenColorCustomizations", { ...current, textMateRules: [...kept, ...ourRules(context)] }, target);
  void vscode.window.showInformationMessage(
    `Blackdoor: added the default .bd colors to your ${inWorkspace ? "workspace" : "user"} settings.`,
  );
}

/** Once per machine: say so when other settings replace the default colors. */
export async function checkColors(context: vscode.ExtensionContext): Promise<void> {
  if (context.globalState.get(COLORS_SHOWN) || !colorsReplaced()) return;
  await context.globalState.update(COLORS_SHOWN, true);
  const add = "Add Blackdoor Colors";
  const choice = await vscode.window.showInformationMessage(
    "Blackdoor: your editor.tokenColorCustomizations setting replaces the default .bd colors. " +
      "Add them to your settings? (Later: run “Blackdoor: Add Default Colors to Settings”.)",
    add,
  );
  if (choice === add) await addDefaultColors(context);
}

/** Other installed extensions that register a different language for `.bd`. */
function rivals(context: vscode.ExtensionContext): { names: string[]; languages: Set<string> } {
  const names: string[] = [];
  const languages = new Set<string>();
  for (const ext of vscode.extensions.all) {
    if (ext.id.toLowerCase() === context.extension.id.toLowerCase()) continue;
    const langs: { id?: string; extensions?: string[] }[] = ext.packageJSON?.contributes?.languages ?? [];
    let claims = false;
    for (const l of langs) {
      if (l.id && l.id !== "blackdoor" && l.extensions?.some((e) => e.toLowerCase() === ".bd")) {
        languages.add(l.id);
        claims = true;
      }
    }
    if (claims) names.push(ext.packageJSON?.displayName || ext.id);
  }
  return { names, languages };
}

/**
 * When another extension also claims `.bd` and VS Code opened a script in
 * that extension's language instead, offer to associate `.bd` with Blackdoor.
 */
export async function checkConflict(context: vscode.ExtensionContext, doc: vscode.TextDocument): Promise<void> {
  if (doc.languageId === "blackdoor" || !doc.fileName.toLowerCase().endsWith(".bd")) return;
  if (context.globalState.get(CONFLICT_SHOWN)) return;
  const { names, languages } = rivals(context);
  if (!languages.has(doc.languageId)) return;
  const files = vscode.workspace.getConfiguration("files");
  if (files.get<Record<string, string>>("associations")?.["*.bd"]) return; // already decided
  await context.globalState.update(CONFLICT_SHOWN, true);
  const use = "Always Use Blackdoor for .bd";
  const choice = await vscode.window.showInformationMessage(
    `Blackdoor: ${names.join(", ")} also registers .bd files, and VS Code opened this script with it. ` +
      "Use Blackdoor for .bd files instead?",
    use,
  );
  if (choice !== use) return;
  const current = files.inspect<Record<string, string>>("associations")?.globalValue ?? {};
  await files.update("associations", { ...current, "*.bd": "blackdoor" }, vscode.ConfigurationTarget.Global);
  await vscode.languages.setTextDocumentLanguage(doc, "blackdoor");
}
