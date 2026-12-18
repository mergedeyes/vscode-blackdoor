//! Editor features computed from an `Analysis`: hover, completion,
//! signature help, definition, references, outline, code lenses.

use crate::analysis::*;
use crate::catalog::{Func as CFunc, catalog};
use crate::syntax::{Pos, Span, Tok};
use crate::text::{self, byte_of_col, col_of_byte, enclosing_call, in_comment, open_string};
use crate::types::{Kind, Shape, Ty};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use tower_lsp_server::ls_types::*;

pub fn pos(p: Position) -> Pos {
    Pos::new(p.line, p.character)
}

pub fn range(s: Span) -> Range {
    Range::new(Position::new(s.start.line, s.start.col), Position::new(s.end.line, s.end.col))
}

fn code(s: &str) -> String {
    format!("```blackdoor\n{s}\n```")
}

fn markdown(value: String) -> MarkupContent {
    MarkupContent { kind: MarkupKind::Markdown, value }
}

// ---- hover ------------------------------------------------------------------

pub fn hover(a: &Analysis, p: Pos, root: Option<&Path>) -> Option<Hover> {
    if let Some(pd) = a.params.iter().find(|pd| pd.span.contains(p)) {
        return Some(make_hover(param_markdown(a, &pd.name), pd.span));
    }
    if let Some(r) = a.ref_at(p) {
        if let Some(md) = target_markdown(a, &r.target, root) {
            return Some(make_hover(md, r.span));
        }
        return None;
    }
    if let Some((ev, span)) = event_at(a, p) {
        return Some(make_hover(ev.markdown(), span));
    }
    // Keywords (and `render` in `render:`).
    let i = a.tokens.iter().position(|t| t.span.contains(p) && t.span.start != t.span.end)?;
    let t = &a.tokens[i];
    let name = match &t.tok {
        Tok::Kw(k) => k.as_str(),
        Tok::Name(n) if n == "render" && a.tokens.get(i + 1).is_some_and(|n| n.is_op(crate::syntax::Op::Colon)) => "render",
        _ => return None,
    };
    let kw = catalog().keyword(name)?;
    Some(make_hover(kw.markdown.clone(), t.span))
}

/// A known event name in `daemon_listen("...")` or `emit_event(conn, "...")`.
fn event_at(a: &Analysis, p: Pos) -> Option<(&'static crate::catalog::Event, Span)> {
    let mut found = None;
    a.module.walk_exprs(&mut |e| {
        let crate::ast::ExprKind::Call { args, .. } = &e.kind else { return };
        let idx = match e.call_name() {
            Some("daemon_listen") => 0,
            Some("emit_event") => 1,
            _ => return,
        };
        if let Some(arg) = args.get(idx).filter(|x| x.span.contains(p)) {
            if let crate::ast::ExprKind::Str(s) = &arg.kind {
                found = catalog().event(s).map(|ev| (ev, arg.span));
            }
        }
    });
    found
}

fn make_hover(md: String, span: Span) -> Hover {
    Hover { contents: HoverContents::Markup(markdown(md)), range: Some(range(span)) }
}

fn rel(path: &Path, root: Option<&Path>) -> String {
    root.and_then(|r| path.strip_prefix(r).ok()).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn param_markdown(a: &Analysis, name: &str) -> String {
    match a.params.iter().find(|p| p.name == name) {
        Some(p) => {
            let mut line = format!("# @param {}", p.name);
            if !p.description.is_empty() {
                line.push_str(&format!(" \"{}\"", p.description));
            }
            if let Some(d) = &p.default {
                line.push_str(&format!(" default={d}"));
            } else if p.optional {
                line.push_str(" optional");
            }
            let mut out = vec![code(&line)];
            out.push(match (&p.default, p.optional) {
                (Some(d), _) => format!("Script parameter, default `{d}`. Declared on line {}.", p.line + 1),
                (None, true) => format!("Optional script parameter. Declared on line {}.", p.line + 1),
                (None, false) => format!(
                    "Required script parameter: running the script without it prints usage instead. Declared on line {}.",
                    p.line + 1
                ),
            });
            if !p.in_header {
                out.push("**Not read by the game**: `# @param` lines must be in the comment block at the top.".into());
            }
            out.join("\n\n")
        }
        None => format!("{}\n\nNo `# @param {name}` line at the top of this script.", code(&format!("get_param(\"{name}\")"))),
    }
}

fn fields_line(f: &str) -> Option<String> {
    let func = catalog().function(f)?;
    if func.return_props.is_empty() {
        return None;
    }
    let fields: Vec<String> = func.return_props.iter().map(|p| format!("`{}` {}", p.name, p.ty)).collect();
    Some(format!("**Fields:** {}", fields.join(" · ")))
}

/// Extra lines describing a value's type: its fields, and where it comes from.
fn type_notes(t: &Ty) -> Vec<String> {
    let mut out = Vec::new();
    let base = t.without_none();
    match &base {
        Ty::Object(Shape::Api(f)) => {
            out.push(format!("Returned by `{f}()`."));
            out.extend(fields_line(f));
        }
        Ty::List(e) => {
            if let Ty::Object(Shape::Api(f)) = &**e {
                out.push(format!("Returned by `{f}()`."));
                if let Some(l) = fields_line(f) {
                    out.push(l.replace("**Fields:**", "**Each item has:**"));
                }
            }
        }
        Ty::Object(Shape::Literal(fields)) if !fields.is_empty() => {
            let f: Vec<String> = fields.iter().map(|(k, t)| format!("`{k}` {}", t.display())).collect();
            out.push(format!("**Keys:** {}", f.join(" · ")));
        }
        Ty::Object(Shape::Error) => out.push("**Fields:** `message` string · `line` number".into()),
        _ => {}
    }
    out
}

fn target_markdown(a: &Analysis, t: &Target, root: Option<&Path>) -> Option<String> {
    match t {
        Target::Decl(d) => Some(decl_markdown(a, *d, root)),
        Target::Api(n) => catalog().function(n).map(|f| f.markdown.clone()),
        Target::Method { name, receivers } => {
            let docs: Vec<&CFunc> = catalog()
                .methods_named(name)
                .into_iter()
                .filter(|m| receivers.is_empty() || receivers.contains(&m.category.as_str()))
                .collect();
            if docs.is_empty() { None } else { Some(docs.iter().map(|m| m.markdown.clone()).collect::<Vec<_>>().join("\n\n---\n\n")) }
        }
        Target::Field { name, owner } => field_markdown(name, owner),
        Target::Color(c) => catalog().color_markdown.get(c.as_deref().unwrap_or("")).cloned(),
        Target::Param(n) => Some(param_markdown(a, n)),
        Target::Import(i) => Some(import_markdown(&a.imports[*i], root)),
        Target::Member { import, name } => {
            let imp = &a.imports[*import];
            let e = imp.exports.iter().find(|e| &e.name == name)?;
            let file = imp.file.as_deref().map(|f| rel(f, root)).unwrap_or_default();
            let sig = if e.is_func { format!("func {}", label(&e.name, &e.params)) } else { format!("var {}", e.name) };
            Some(format!("{}\n\nDefined in `{file}`, line {}.", code(&sig), e.span.start.line + 1))
        }
        Target::Unknown => None,
    }
}

fn import_markdown(imp: &ImportInfo, root: Option<&Path>) -> String {
    let head = code(&match &imp.alias {
        Some(a) => format!("import \"{}\" as {a}", imp.path),
        None => format!("import \"{}\"", imp.path),
    });
    match &imp.file {
        Some(f) => {
            let names: Vec<String> = imp.exports.iter().filter(|e| e.is_func).map(|e| format!("`{}`", label(&e.name, &e.params))).collect();
            let mut s = format!("{head}\n\nResolves to `{}`.", rel(f, root));
            if !names.is_empty() {
                s.push_str(&format!("\n\n**Functions:** {}", names.join(" · ")));
            }
            s
        }
        None => format!(
            "{head}\n\nNot found in this workspace. In the game, a bare name is looked up along `path` in blackdoor.conf (`~/scripts`, then `/mnt`, by default)."
        ),
    }
}

fn decl_markdown(a: &Analysis, d: DeclId, root: Option<&Path>) -> String {
    let decl = &a.decls[d];
    let line = decl.span.start.line + 1;
    match decl.kind {
        DeclKind::Func => {
            let f = &a.funcs[decl.func.unwrap()];
            let mut out = vec![code(&format!("func {}", f.label()))];
            let ret = f.ret.display();
            out.push(if ret == "unknown" { format!("Defined on line {line}.") } else { format!("Defined on line {line}. Returns {ret}.") });
            if let Some(api) = catalog().function(&f.name) {
                out.push(format!(
                    "Replaces the {} `{}()` in this script.",
                    if api.category == "Language Builtins" { "builtin" } else { "API function" },
                    api.name
                ));
            }
            out.join("\n\n")
        }
        DeclKind::Import | DeclKind::Imported => match decl.import {
            Some((i, Some(e))) => {
                let imp = &a.imports[i];
                let ex = &imp.exports[e];
                let sig = if ex.is_func { format!("func {}", label(&ex.name, &ex.params)) } else { format!("var {}", ex.name) };
                let file = imp.file.as_deref().map(|f| rel(f, root)).unwrap_or_default();
                format!("{}\n\nFrom `{file}` (line {}).", code(&sig), ex.span.start.line + 1)
            }
            Some((i, None)) => import_markdown(&a.imports[i], root),
            None => code(&decl.name),
        },
        kind => {
            let prefix = match kind {
                DeclKind::Param => "(parameter) ",
                DeclKind::LoopVar => "(loop variable) ",
                DeclKind::CatchVar => "(error) ",
                _ => "var ",
            };
            let mut out = vec![code(&format!("{prefix}{}: {}", decl.name, decl.ty.display()))];
            out.extend(type_notes(&decl.ty));
            out.push(format!("Declared on line {line}."));
            out.join("\n\n")
        }
    }
}

fn field_markdown(name: &str, owner: &Ty) -> Option<String> {
    let owner = owner.without_none();
    let members: Vec<&Ty> = match &owner {
        Ty::Union(v) => v.iter().collect(),
        t => vec![t],
    };
    let mut sources: Vec<String> = Vec::new();
    let mut ty: Option<String> = None;
    for m in members {
        match m {
            Ty::Object(Shape::Api(f)) => {
                if let Some(p) = catalog().function(f).and_then(|func| func.return_props.iter().find(|p| p.name == name)) {
                    ty.get_or_insert_with(|| p.ty.clone());
                    let items = catalog().function(f).and_then(|func| func.returns.clone()).is_some_and(|r| r.starts_with("list"));
                    sources.push(format!("`{f}()`{}", if items { " (items)" } else { "" }));
                }
            }
            Ty::Object(Shape::Error) if name == "message" || name == "line" => {
                ty = Some(if name == "message" { "string" } else { "number" }.into());
                sources.push("the error bound by `catch e:`".into());
            }
            Ty::Object(Shape::Literal(fields)) => {
                if let Some((_, t)) = fields.iter().find(|(k, _)| k == name) {
                    ty.get_or_insert_with(|| t.display());
                    sources.push("an object literal in this file".into());
                }
            }
            _ => {}
        }
    }
    match ty {
        Some(t) => Some(format!("{}\n\nField of {}.", code(&format!("{name}: {t}")), sources.join(" or "))),
        // Receiver unknown: explain the field by name.
        None => catalog().property(name).map(|p| p.markdown.clone()),
    }
}

// ---- completion -------------------------------------------------------------

/// Things completion needs besides the analysis.
pub struct CompletionEnv<'a> {
    /// Script names importable from this workspace.
    pub scripts: &'a [String],
}

fn item(label: &str, kind: CompletionItemKind) -> CompletionItem {
    CompletionItem { label: label.to_string(), kind: Some(kind), ..Default::default() }
}

fn with_doc(mut i: CompletionItem, md: String) -> CompletionItem {
    i.documentation = Some(Documentation::MarkupContent(markdown(md)));
    i
}

pub fn completion(a: &Analysis, src: &str, p: Pos, env: &CompletionEnv) -> Vec<CompletionItem> {
    let line = text::line(src, p.line);
    let cut = byte_of_col(line, p.col);
    let prefix = &line[..cut];
    if in_comment(prefix) {
        return Vec::new();
    }
    if let Some(start) = open_string(prefix) {
        return string_completion(a, prefix, start, p, env);
    }

    // After a dot: members.
    let word_start = prefix.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(|i| i + 1).unwrap_or(0);
    let before_word = prefix[..word_start].trim_end();
    if let Some(head) = before_word.strip_suffix('.') {
        if head.trim_end().ends_with(|c: char| c.is_ascii_digit())
            && !head.trim_end().ends_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        {
            // Typing a number like `0.5`.
            let tail = head.trim_end();
            let num_start = tail.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).map(|i| i + 1).unwrap_or(0);
            if tail[num_start..].chars().all(|c| c.is_ascii_digit()) {
                return Vec::new();
            }
        }
        if head.trim_end().ends_with("Color") && !head.trim_end().ends_with(".Color") {
            return catalog()
                .colors
                .iter()
                .map(|c| with_doc(item(c, CompletionItemKind::ENUM_MEMBER), catalog().color_markdown[c].clone()))
                .collect();
        }
        let dot_col = col_of_byte(line, before_word.len() - 1);
        let recv = a.dots.iter().find(|(s, _)| s.start == Pos::new(p.line, dot_col)).map(|(_, t)| t.clone()).unwrap_or(Ty::Unknown);
        return member_completion(a, &recv);
    }

    // Naming something new: nothing useful to offer.
    let words: Vec<&str> = before_word.split_whitespace().collect();
    if matches!(words.last(), Some(&"func") | Some(&"var")) || (words.first() == Some(&"for") && words.len() == 1) {
        return Vec::new();
    }

    let rest = &line[cut..];
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let add_parens = !rest.trim_start().starts_with('(');
    let mut items = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();

    // The script's own names first.
    for d in a.visible_at(p) {
        let decl = &a.decls[d];
        if decl.span.start.line == p.line && decl.kind == DeclKind::Var {
            continue; // the variable being declared right here
        }
        taken.insert(decl.name.clone());
        let mut it = match decl.kind {
            DeclKind::Func => {
                let f = &a.funcs[decl.func.unwrap()];
                let mut it = item(&decl.name, CompletionItemKind::FUNCTION);
                it.detail = Some(format!("func {}", f.label()));
                it.label_details = Some(CompletionItemLabelDetails { detail: None, description: Some("this file".into()) });
                // Often passed by name (daemon_listen callbacks), so no parentheses.
                it
            }
            DeclKind::Import => item(&decl.name, CompletionItemKind::MODULE),
            DeclKind::Imported => item(&decl.name, CompletionItemKind::FUNCTION),
            _ => {
                let mut it = item(&decl.name, CompletionItemKind::VARIABLE);
                if decl.ty != Ty::Unknown {
                    it.detail = Some(decl.ty.display());
                }
                it
            }
        };
        it.sort_text = Some(format!("0{}", decl.name));
        items.push(it);
    }
    for f in &catalog().functions {
        if taken.contains(&f.name) {
            continue;
        }
        let mut it = item(&f.name, CompletionItemKind::FUNCTION);
        it.label_details = Some(CompletionItemLabelDetails { detail: None, description: Some(f.category.clone()) });
        it.detail = Some(f.detail.lines().last().unwrap_or("").to_string());
        it.data = Some(json!({ "fn": f.name }));
        if add_parens {
            it.insert_text = Some(format!("{}($0)", f.name));
            it.insert_text_format = Some(InsertTextFormat::SNIPPET);
            it.command =
                Some(Command { title: "Parameter hints".into(), command: "editor.action.triggerParameterHints".into(), arguments: None });
        }
        it.sort_text = Some(format!("1{}", f.name));
        items.push(it);
    }
    for k in &catalog().keywords {
        let constant = matches!(k.name.as_str(), "true" | "false" | "none");
        let mut it = item(&k.name, if constant { CompletionItemKind::CONSTANT } else { CompletionItemKind::KEYWORD });
        it.data = Some(json!({ "kw": k.name }));
        it.sort_text = Some(format!("2{}", k.name));
        items.push(it);
    }
    let mut color = item("Color", CompletionItemKind::ENUM);
    color.documentation = Some(Documentation::MarkupContent(markdown(catalog().color_markdown[""].clone())));
    items.push(color);
    items
}

fn member_completion(a: &Analysis, recv: &Ty) -> Vec<CompletionItem> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |items: &mut Vec<CompletionItem>, it: CompletionItem| {
        if seen.insert(it.label.clone()) {
            items.push(it);
        }
    };
    let method_item = |m: &CFunc| -> CompletionItem {
        let mut it = item(&m.name, CompletionItemKind::METHOD);
        it.label_details = Some(CompletionItemLabelDetails { detail: None, description: Some(m.category.clone()) });
        it.detail = Some(m.detail.lines().last().unwrap_or("").to_string());
        it.data = Some(json!({ "method": m.name, "recv": m.category }));
        it
    };
    let field_item = |name: &str, ty: &str, md: Option<String>| -> CompletionItem {
        let mut it = item(name, CompletionItemKind::FIELD);
        it.detail = Some(ty.to_string());
        if let Some(md) = md {
            it = with_doc(it, md);
        }
        it
    };
    let members: Vec<Ty> = match recv.without_none() {
        Ty::Union(v) => v,
        t => vec![t],
    };
    let mut known = true;
    for m in &members {
        match m {
            Ty::String | Ty::List(_) => {
                let r = m.kind().and_then(|k| k.receiver()).unwrap();
                for meth in catalog().methods_of(r) {
                    push(&mut items, method_item(meth));
                }
            }
            Ty::Object(shape) => {
                match shape {
                    Shape::Api(f) => {
                        if let Some(func) = catalog().function(f) {
                            for p in &func.return_props {
                                push(&mut items, field_item(&p.name, &p.ty, field_markdown(&p.name, m)));
                            }
                        }
                    }
                    Shape::Literal(fields) => {
                        for (k, t) in fields {
                            push(&mut items, field_item(k, &t.display(), None));
                        }
                    }
                    Shape::Error => {
                        for p in &catalog().error_props {
                            push(&mut items, field_item(&p.name, &p.ty, field_markdown(&p.name, m)));
                        }
                    }
                    Shape::Unknown => known = false,
                }
                for meth in catalog().methods_of("object") {
                    let mut it = method_item(meth);
                    it.sort_text = Some(format!("~{}", meth.name));
                    push(&mut items, it);
                }
            }
            Ty::Module(i) => {
                for e in &a.imports[*i].exports {
                    let mut it = item(&e.name, if e.is_func { CompletionItemKind::FUNCTION } else { CompletionItemKind::VARIABLE });
                    if e.is_func {
                        it.detail = Some(format!("func {}", label(&e.name, &e.params)));
                    }
                    push(&mut items, it);
                }
            }
            Ty::Number | Ty::Bool | Ty::None | Ty::Func(_) => {}
            _ => known = false,
        }
    }
    if !known {
        // Receiver unknown: every method, and every documented result field by name.
        for m in &catalog().methods {
            push(&mut items, method_item(m));
        }
        for p in &catalog().properties {
            let mut it = field_item(&p.name, &p.ty, None);
            it.data = Some(json!({ "prop": p.name }));
            it.sort_text = Some(format!("~{}", p.name));
            push(&mut items, it);
        }
    }
    items
}

fn string_completion(a: &Analysis, prefix: &str, start: usize, p: Pos, env: &CompletionEnv) -> Vec<CompletionItem> {
    let line_start_col = col_of_byte(prefix, start);
    let edit_range = Range::new(Position::new(p.line, line_start_col), Position::new(p.line, p.col));
    let make = |label: &str, kind: CompletionItemKind, doc: Option<String>, detail: Option<String>| -> CompletionItem {
        let mut it = item(label, kind);
        it.text_edit = Some(CompletionTextEdit::Edit(TextEdit { range: edit_range, new_text: label.to_string() }));
        it.filter_text = Some(label.to_string());
        it.detail = detail;
        if let Some(d) = doc {
            it = with_doc(it, d);
        }
        it
    };

    let before = prefix[..start - 1].trim_end();
    if before.trim_start() == "import" || before.ends_with(" import") {
        return env.scripts.iter().map(|s| make(s, CompletionItemKind::FILE, None, None)).collect();
    }

    let Some(call) = enclosing_call(prefix) else { return Vec::new() };
    if call.is_method {
        return Vec::new();
    }
    // The script's own function of that name wins over the catalog.
    if a.decls.iter().any(|d| d.kind == DeclKind::Func && d.name == call.name) {
        return Vec::new();
    }
    match (call.name.as_str(), call.arg) {
        ("get_param", 0) => {
            return a
                .params
                .iter()
                .filter(|pd| pd.in_header)
                .map(|pd| {
                    make(
                        &pd.name,
                        CompletionItemKind::PROPERTY,
                        Some(param_markdown(a, &pd.name)),
                        pd.default.as_ref().map(|d| format!("default {d}")),
                    )
                })
                .collect();
        }
        ("daemon_listen", 0) | ("emit_event", 1) => {
            let mut out: Vec<CompletionItem> =
                catalog().events.iter().map(|e| make(&e.name, CompletionItemKind::EVENT, Some(e.markdown()), None)).collect();
            // Events this script already uses.
            let mut seen: HashSet<String> = catalog().events.iter().map(|e| e.name.clone()).collect();
            a.module.walk_exprs(&mut |e| {
                if let (Some(n), crate::ast::ExprKind::Call { args, .. }) = (e.call_name(), &e.kind) {
                    let idx = match n {
                        "daemon_listen" => 0,
                        "emit_event" => 1,
                        _ => return,
                    };
                    if let Some(crate::ast::Expr { kind: crate::ast::ExprKind::Str(s), .. }) = args.get(idx) {
                        if !s.is_empty() && seen.insert(s.clone()) {
                            out.push(make(s, CompletionItemKind::EVENT, None, Some("used in this script".into())));
                        }
                    }
                }
            });
            return out;
        }
        _ => {}
    }
    let Some(f) = catalog().function(&call.name) else { return Vec::new() };
    let argc = call.arg + 1;
    let Some(param) = f.param_at(call.arg, argc.max(f.arities().into_iter().find(|&n| n > call.arg).unwrap_or(argc))) else {
        return Vec::new();
    };
    param.choices.iter().map(|c| make(c, CompletionItemKind::ENUM_MEMBER, None, Some(format!("{}() {}", f.name, param.name)))).collect()
}

/// Fill in documentation for an item from the catalog (kept out of the list
/// itself, which would otherwise carry every function's full docs).
pub fn resolve(mut it: CompletionItem) -> CompletionItem {
    let Some(data) = it.data.clone() else { return it };
    let md = if let Some(n) = data.get("fn").and_then(Value::as_str) {
        catalog().function(n).map(|f| f.markdown.clone())
    } else if let Some(n) = data.get("kw").and_then(Value::as_str) {
        catalog().keyword(n).map(|k| k.description.clone())
    } else if let (Some(n), Some(r)) = (data.get("method").and_then(Value::as_str), data.get("recv").and_then(Value::as_str)) {
        catalog().method(r, n).map(|m| m.markdown.clone())
    } else if let Some(n) = data.get("prop").and_then(Value::as_str) {
        catalog().property(n).map(|p| p.markdown.clone())
    } else {
        None
    };
    if let Some(md) = md {
        it.documentation = Some(Documentation::MarkupContent(markdown(md)));
    }
    it
}

// ---- signature help ---------------------------------------------------------

fn signature(label: String, params: &[String], doc: Option<String>, param_doc: &dyn Fn(&str) -> Option<String>) -> SignatureInformation {
    let mut at = label.find('(').map(|i| i + 1).unwrap_or(0);
    let parameters = params
        .iter()
        .map(|p| {
            let start = label[at..].find(p.as_str()).map(|i| i + at).unwrap_or(at);
            at = start + p.len();
            ParameterInformation {
                label: ParameterLabel::LabelOffsets([col_of_byte(&label, start), col_of_byte(&label, at)]),
                documentation: param_doc(p).map(Documentation::String),
            }
        })
        .collect();
    SignatureInformation {
        label,
        documentation: doc.map(|d| Documentation::MarkupContent(markdown(d))),
        parameters: Some(parameters),
        active_parameter: None,
    }
}

fn catalog_signatures(f: &CFunc) -> Vec<SignatureInformation> {
    let doc =
        [Some(f.summary.clone()), f.cost_line.clone()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n");
    let param_doc = |name: &str| -> Option<String> {
        let p = f.params.iter().find(|p| p.name == name)?;
        let mut bits: Vec<String> = Vec::new();
        bits.extend(p.ty.clone());
        if p.optional {
            bits.push("optional".into());
        }
        if !p.choices.is_empty() {
            bits.push(p.choices.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(" | "));
        }
        (!bits.is_empty()).then(|| bits.join(", "))
    };
    let receiver = if f.kind == "method" { format!("{}.", f.category) } else { String::new() };
    let ret = f.returns.as_ref().map(|r| format!(" -> {r}")).unwrap_or_default();
    f.overloads
        .iter()
        .map(|ov| signature(format!("{receiver}{}({}){ret}", f.name, ov.join(", ")), ov, Some(doc.clone()), &param_doc))
        .collect()
}

fn user_signature(name: &str, params: &[(String, Option<String>)], doc: String) -> SignatureInformation {
    let shown: Vec<String> = params.iter().map(|(n, d)| d.as_ref().map(|d| format!("{n}={d}")).unwrap_or_else(|| n.clone())).collect();
    let optional: Vec<bool> = params.iter().map(|(_, d)| d.is_some()).collect();
    let label = format!("{name}({})", shown.join(", "));
    let lookup = |p: &str| shown.iter().position(|s| s == p).and_then(|i| optional[i].then(|| "optional".to_string()));
    signature(label, &shown, Some(doc), &lookup)
}

pub fn signature_help(a: &Analysis, src: &str, p: Pos, previous: Option<u32>) -> Option<SignatureHelp> {
    let line = text::line(src, p.line);
    let prefix = &line[..byte_of_col(line, p.col)];
    let call = enclosing_call(prefix)?;
    let mut sigs: Vec<SignatureInformation> = Vec::new();
    if call.is_method {
        let dot = prefix[..call.name_at].trim_end();
        let dot_col = col_of_byte(line, dot.len().saturating_sub(1));
        let recv = a.dots.iter().find(|(s, _)| s.start == Pos::new(p.line, dot_col)).map(|(_, t)| t.clone()).unwrap_or(Ty::Unknown);
        if let Ty::Module(i) = recv {
            let imp = &a.imports[i];
            if let Some(e) = imp.exports.iter().find(|e| e.name == call.name && e.is_func) {
                sigs.push(user_signature(&e.name, &e.params, format!("From `{}`.", imp.path)));
            }
        } else {
            let receivers: Option<&str> = recv.without_none().kind().and_then(Kind::receiver);
            for m in catalog().methods_named(&call.name) {
                if receivers.is_none_or(|r| r == m.category) {
                    sigs.extend(catalog_signatures(m));
                }
            }
        }
    } else if let Some(d) = a.visible_at(p).into_iter().find(|&d| a.decls[d].name == call.name) {
        let decl = &a.decls[d];
        match (decl.kind, decl.func, decl.import) {
            (DeclKind::Func, Some(f), _) => {
                let f = &a.funcs[f];
                sigs.push(user_signature(&f.name, &f.params, format!("Defined in this file, line {}.", decl.span.start.line + 1)));
            }
            (DeclKind::Imported, _, Some((i, Some(e)))) => {
                let ex = &a.imports[i].exports[e];
                sigs.push(user_signature(&ex.name, &ex.params, format!("From `{}`.", a.imports[i].path)));
            }
            _ => {}
        }
    } else if let Some(f) = catalog().function(&call.name) {
        sigs = catalog_signatures(f);
    }
    if sigs.is_empty() {
        return None;
    }
    let fits = |s: &SignatureInformation| s.parameters.as_ref().is_some_and(|ps| ps.len() > call.arg);
    let active = match previous {
        Some(i) if sigs.get(i as usize).is_some_and(fits) => i,
        _ => sigs.iter().position(fits).unwrap_or(sigs.len() - 1) as u32,
    };
    Some(SignatureHelp { signatures: sigs, active_signature: Some(active), active_parameter: Some(call.arg as u32) })
}

// ---- definition, references ---------------------------------------------------

/// Where something at `p` is defined: (file, or None for this one; span).
pub fn definition(a: &Analysis, p: Pos) -> Option<(Option<PathBuf>, Span)> {
    let r = a.ref_at(p)?;
    match &r.target {
        Target::Decl(d) => {
            let decl = &a.decls[*d];
            match decl.import {
                Some((i, Some(e))) => Some((a.imports[i].file.clone(), a.imports[i].exports[e].span)),
                Some((_i, None)) if decl.kind == DeclKind::Import && r.span != decl.span => Some((None, decl.span)),
                Some((i, None)) => a.imports[i].file.clone().map(|f| (Some(f), Span::default())),
                None => Some((None, decl.span)),
            }
        }
        Target::Import(i) => a.imports[*i].file.clone().map(|f| (Some(f), Span::default())),
        Target::Member { import, name } => {
            let imp = &a.imports[*import];
            let e = imp.exports.iter().find(|e| &e.name == name)?;
            Some((imp.file.clone(), e.span))
        }
        Target::Param(n) => a.params.iter().find(|pd| &pd.name == n).map(|pd| (None, pd.span)),
        _ => None,
    }
}

/// Every reference to the declaration at `p` in this file (declaration included).
pub fn references(a: &Analysis, p: Pos) -> Vec<Span> {
    let Some(Target::Decl(d)) = a.ref_at(p).map(|r| &r.target) else {
        // `# @param` names and the get_param("...") strings that read them.
        let name =
            a.params.iter().find(|pd| pd.span.contains(p)).map(|pd| pd.name.clone()).or_else(|| match a.ref_at(p).map(|r| &r.target) {
                Some(Target::Param(n)) => Some(n.clone()),
                _ => None,
            });
        let Some(name) = name else { return Vec::new() };
        let mut out: Vec<Span> = a.params.iter().filter(|pd| pd.name == name).map(|pd| pd.span).collect();
        out.extend(a.refs.iter().filter(|r| matches!(&r.target, Target::Param(n) if *n == name)).map(|r| r.span));
        return out;
    };
    let d = *d;
    a.refs.iter().filter(|r| matches!(r.target, Target::Decl(x) if x == d)).map(|r| r.span).collect()
}

// ---- outline ------------------------------------------------------------------

#[allow(deprecated)]
pub fn symbols(a: &Analysis) -> Vec<DocumentSymbol> {
    let sym = |name: &str, detail: Option<String>, kind: SymbolKind, full: Span, sel: Span, children: Option<Vec<DocumentSymbol>>| {
        DocumentSymbol {
            name: name.to_string(),
            detail,
            kind,
            tags: None,
            deprecated: None,
            range: range(full),
            selection_range: range(sel),
            children,
        }
    };
    let mut out = Vec::new();
    for d in &a.decls {
        if d.scope != 0 {
            continue;
        }
        match d.kind {
            DeclKind::Func => {
                let f = &a.funcs[d.func.unwrap()];
                out.push(sym(&d.name, Some(f.label()), SymbolKind::FUNCTION, d.full, d.span, None));
            }
            DeclKind::Var => {
                let detail = (d.ty != Ty::Unknown).then(|| d.ty.display());
                out.push(sym(&d.name, detail, SymbolKind::VARIABLE, d.full, d.span, None));
            }
            DeclKind::Import if a.refs.iter().any(|r| r.span == d.span) => {
                out.push(sym(&d.name, None, SymbolKind::MODULE, d.full, d.span, None));
            }
            _ => {}
        }
    }
    for p in a.params.iter().filter(|p| p.in_header) {
        out.push(sym(&p.name, Some("@param".into()), SymbolKind::PROPERTY, p.span, p.span, None));
    }
    out.sort_by_key(|s| (s.range.start.line, s.range.start.character));
    out
}

// ---- code lens ------------------------------------------------------------------

pub fn tick_lenses(a: &Analysis) -> Vec<CodeLens> {
    a.loops
        .iter()
        .map(|l| {
            let c = l.cost;
            let n = if c.min == c.max { format!("{}", c.max) } else { format!("{}–{}", c.min, c.max) };
            let title = if c.unbounded {
                format!("≥ {} ticks per iteration (plus nested loops)", c.min)
            } else {
                format!("~{n} ticks per iteration")
            };
            CodeLens { range: range(l.keyword), command: Some(Command { title, command: String::new(), arguments: None }), data: None }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn an(src: &str) -> Analysis {
        analyze(src, &NoImports)
    }

    fn hover_text(src: &str, line: u32, col: u32) -> String {
        let a = an(src);
        match hover(&a, Pos::new(line, col), None).map(|h| h.contents) {
            Some(HoverContents::Markup(m)) => m.value,
            _ => String::new(),
        }
    }

    fn labels(items: &[CompletionItem]) -> Vec<String> {
        items.iter().map(|i| i.label.clone()).collect()
    }

    #[test]
    fn hover_narrows_fields_to_the_receiver() {
        let src = "var r = crack(c)\nlog(r.success)\nvar k = get_key()\nlog(k.key)\n";
        let h = hover_text(src, 1, 7);
        assert!(h.contains("success: bool") && h.contains("`crack()`") && !h.contains("brute_web"), "{h}");
        let h = hover_text(src, 3, 7);
        assert!(h.contains("key: string") && h.contains("`get_key()`"), "{h}");
    }

    #[test]
    fn hover_on_variables_shows_type_and_fields() {
        let h = hover_text("var c = connect(\"a\", 22)\n", 0, 4);
        assert!(h.contains("var c: object") && h.contains("Returned by `connect()`") && h.contains("`trace_time` number"), "{h}");
    }

    #[test]
    fn daemon_callbacks_get_the_event_payload() {
        let src = "func on_auth(p):\n    log(p.user)\ndaemon_listen(\"auth_attempt\", on_auth)\n";
        let h = hover_text(src, 2, 18);
        assert!(h.contains("event \"auth_attempt\"") && h.contains("`user` string"), "{h}");
        let h = hover_text(src, 1, 11);
        assert!(h.contains("user: string"), "{h}");
        let a = an(src);
        let items = labels(&completion(&a, src, Pos::new(1, 10), &CompletionEnv { scripts: &[] }));
        assert!(items[0] == "user" && items.contains(&"has".to_string()) && !items.contains(&"success".to_string()), "{items:?}");
    }

    #[test]
    fn hover_on_methods_uses_the_receiver_type() {
        let h = hover_text("var s = \"a\"\ns.contains(\"x\")\nvar l = [1]\nl.contains(1)\n", 1, 3);
        assert!(h.contains("string.contains") && !h.contains("list.contains"), "{h}");
        let h = hover_text("x.contains(1)\n", 0, 3);
        assert!(h.contains("string.contains") && h.contains("list.contains"), "{h}");
    }

    #[test]
    fn hover_on_api_keywords_params() {
        let src = "# @param port \"Port\" default=22\nvar p = get_param(\"port\")\nwhile true:\n    render:\n        pass\n";
        assert!(hover_text(src, 1, 10).contains("+0 ticks") || hover_text(src, 1, 10).contains("language builtin"));
        assert!(hover_text(src, 1, 20).contains("default `22`"));
        assert!(hover_text(src, 0, 11).contains("Script parameter"));
        assert!(hover_text(src, 2, 1).contains("`while`"));
        assert!(hover_text(src, 3, 6).contains("render:"));
    }

    #[test]
    fn member_completion_by_type() {
        let src = "var s = \"a\"\ns.\nvar r = crack(c)\nr.\nunknown.\n";
        let a = an(src);
        let s = labels(&completion(&a, src, Pos::new(1, 2), &CompletionEnv { scripts: &[] }));
        assert!(s.contains(&"lower".to_string()) && !s.contains(&"append".to_string()), "{s:?}");
        let r = labels(&completion(&a, src, Pos::new(3, 2), &CompletionEnv { scripts: &[] }));
        assert!(r.contains(&"password".to_string()) && !r.contains(&"html".to_string()), "{r:?}");
        let u = labels(&completion(&a, src, Pos::new(4, 8), &CompletionEnv { scripts: &[] }));
        assert!(u.contains(&"append".to_string()) && u.contains(&"html".to_string()));
    }

    #[test]
    fn string_completions() {
        let src = "# @param target \"T\"\nget_param(\"\")\nencode(\"\", x)\ndaemon_listen(\"\", f)\nemit_event(c, \"custom\")\n";
        let a = an(src);
        let env = CompletionEnv { scripts: &[] };
        assert_eq!(labels(&completion(&a, src, Pos::new(1, 11), &env)), vec!["target"]);
        assert_eq!(labels(&completion(&a, src, Pos::new(2, 8), &env)), vec!["base64", "hex", "rot13", "url"]);
        let ev = labels(&completion(&a, src, Pos::new(3, 15), &env));
        assert!(ev.contains(&"interval".to_string()) && ev.contains(&"custom".to_string()), "{ev:?}");
    }

    #[test]
    fn identifier_completion_is_scope_aware() {
        let src = "var top = 1\nif top:\n    var inner = 2\n\nx\n";
        let a = an(src);
        let l = labels(&completion(&a, src, Pos::new(4, 1), &CompletionEnv { scripts: &[] }));
        assert!(l.contains(&"top".to_string()) && !l.contains(&"inner".to_string()) && l.contains(&"connect".to_string()));
    }

    #[test]
    fn signature_help_for_user_api_and_methods() {
        let src = "func f(a, b=2):\n    pass\nf(1, \nconnect(\"x\", \nvar s = \"a\"\ns.substr(0, \n";
        let a = an(src);
        let h = signature_help(&a, src, Pos::new(2, 5), None).unwrap();
        assert_eq!(h.signatures[0].label, "f(a, b=2)");
        assert_eq!(h.active_parameter, Some(1));
        let h = signature_help(&a, src, Pos::new(3, 13), None).unwrap();
        assert_eq!(h.signatures.len(), 2);
        let h = signature_help(&a, src, Pos::new(5, 12), None).unwrap();
        assert!(h.signatures.iter().all(|s| s.label.starts_with("string.substr")));
    }

    #[test]
    fn definition_and_references() {
        let src = "var x = 1\nfunc f(p):\n    return p + x\nlog(f(x))\n";
        let a = an(src);
        let (file, span) = definition(&a, Pos::new(3, 7)).unwrap();
        assert!(file.is_none());
        assert_eq!(span.start, Pos::new(0, 4));
        assert_eq!(references(&a, Pos::new(0, 4)).len(), 3);
        assert_eq!(references(&a, Pos::new(2, 11)).len(), 2);
    }

    #[test]
    fn outline_and_lenses() {
        let src = "# @param t \"T\"\nvar a = 1\nfunc f():\n    var b = 2\nwhile true:\n    sleep(1)\n";
        let a = an(src);
        let names: Vec<String> = symbols(&a).iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, vec!["t", "a", "f"]);
        let lens = tick_lenses(&a);
        assert_eq!(lens.len(), 1);
        assert_eq!(lens[0].command.as_ref().unwrap().title, "~2 ticks per iteration");
    }
}
