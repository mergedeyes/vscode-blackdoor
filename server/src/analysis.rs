//! Semantic analysis of one script: scopes and name resolution, type
//! deduction, diagnostics, and the facts the editor features need (what each
//! name refers to, the type of each expression, loop costs).
//!
//! Scoping follows the language docs: `func` bodies and the blocks of
//! `if`/`elif`/`else`/`while`/`for`/`try`/`catch` each get their own scope;
//! `render:` shares the surrounding one. Functions are visible in their whole
//! block (they're usually called from below and passed by name), and a
//! function body sees every top-level declaration, since it runs later.

use crate::ast::*;
use crate::catalog::{Func as CFunc, catalog};
use crate::parser::parse;
use crate::syntax::*;
use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub type DeclId = usize;
pub type ScopeId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclKind {
    Var,
    Param,
    Func,
    LoopVar,
    CatchVar,
    /// `import "x" as name`, or the bare import's own name.
    Import,
    /// A top-level name of a bare-imported script.
    Imported,
}

#[derive(Clone, Debug)]
pub struct Decl {
    pub name: String,
    pub kind: DeclKind,
    /// The name where it is declared.
    pub span: Span,
    /// The whole declaring statement.
    pub full: Span,
    pub scope: ScopeId,
    /// For functions: index into `Analysis::funcs`.
    pub func: Option<usize>,
    /// For imports: index into `Analysis::imports` (and the export, if any).
    pub import: Option<(usize, Option<usize>)>,
    pub ty: Ty,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Module,
    Function,
    Block(&'static str),
}

#[derive(Clone, Debug)]
pub struct Scope {
    pub parent: Option<ScopeId>,
    pub kind: ScopeKind,
    pub span: Span,
    /// Column of the block's statements (0 for the module).
    pub indent: u32,
    pub decls: Vec<DeclId>,
    /// The enclosing function, if any.
    pub func: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct FuncInfo {
    pub decl: DeclId,
    pub name: String,
    /// Name and default (as written) of each parameter.
    pub params: Vec<(String, Option<String>)>,
    pub ret: Ty,
}

impl FuncInfo {
    pub fn required(&self) -> usize {
        self.params.iter().filter(|p| p.1.is_none()).count()
    }
    pub fn label(&self) -> String {
        label(&self.name, &self.params)
    }
}

pub fn label(name: &str, params: &[(String, Option<String>)]) -> String {
    let ps: Vec<String> = params
        .iter()
        .map(|(n, d)| match d {
            Some(d) => format!("{n}={d}"),
            None => n.clone(),
        })
        .collect();
    format!("{name}({})", ps.join(", "))
}

#[derive(Clone, Debug)]
pub enum Target {
    Decl(DeclId),
    Api(String),
    /// A method call; `receivers` are the receiver types it may be on.
    Method {
        name: String,
        receivers: Vec<&'static str>,
    },
    /// A field read; `owner` is the receiver's type.
    Field {
        name: String,
        owner: Ty,
    },
    Color(Option<String>),
    /// A `# @param` name inside `get_param("...")`.
    Param(String),
    Import(usize),
    Member {
        import: usize,
        name: String,
    },
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Ref {
    pub span: Span,
    pub target: Target,
}

#[derive(Clone, Debug)]
pub struct ParamDecl {
    pub name: String,
    pub description: String,
    pub default: Option<String>,
    pub optional: bool,
    pub span: Span,
    pub line: u32,
    /// In the leading comment block, where the game reads it.
    pub in_header: bool,
}

#[derive(Clone, Debug)]
pub struct Export {
    pub name: String,
    pub is_func: bool,
    pub params: Vec<(String, Option<String>)>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct ImportInfo {
    pub path: String,
    pub alias: Option<String>,
    pub file: Option<PathBuf>,
    pub exports: Vec<Export>,
}

/// Finds imported scripts: returns the file and its text.
pub trait ImportResolver {
    fn resolve(&self, name: &str) -> Option<(PathBuf, String)>;
}

#[cfg(test)]
pub struct NoImports;
#[cfg(test)]
impl ImportResolver for NoImports {
    fn resolve(&self, _: &str) -> Option<(PathBuf, String)> {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub min: u32,
    pub max: u32,
    /// Contains a nested loop or recursion, so `max` is only a lower bound.
    pub unbounded: bool,
}

impl Cost {
    fn fixed(n: u32) -> Cost {
        Cost { min: n, max: n, unbounded: false }
    }
    fn add(self, o: Cost) -> Cost {
        Cost { min: self.min + o.min, max: self.max + o.max, unbounded: self.unbounded || o.unbounded }
    }
}

#[derive(Clone, Debug)]
pub struct LoopCost {
    pub keyword: Span,
    pub cost: Cost,
}

pub struct Analysis {
    pub module: Module,
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub lines: Vec<LineInfo>,
    pub diags: Vec<Diag>,
    pub has_syntax_errors: bool,
    pub decls: Vec<Decl>,
    pub scopes: Vec<Scope>,
    pub funcs: Vec<FuncInfo>,
    pub refs: Vec<Ref>,
    pub params: Vec<ParamDecl>,
    pub imports: Vec<ImportInfo>,
    /// Every `.` with the type of what's before it (member completion).
    pub dots: Vec<(Span, Ty)>,
    pub loops: Vec<LoopCost>,
}

impl Analysis {
    /// The reference at `p` (the innermost, if several touch it).
    pub fn ref_at(&self, p: Pos) -> Option<&Ref> {
        self.refs
            .iter()
            .filter(|r| r.span.contains(p))
            .min_by_key(|r| (r.span.end.line - r.span.start.line, r.span.end.col.wrapping_sub(r.span.start.col)))
    }

    /// Declarations visible at `p`, innermost first, without duplicates.
    pub fn visible_at(&self, p: Pos) -> Vec<DeclId> {
        let mut scope = self.scope_at(p);
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut crossed_function = false;
        while let Some(s) = scope {
            let sc = &self.scopes[s];
            for &d in sc.decls.iter().rev() {
                let decl = &self.decls[d];
                let ordered = !crossed_function && decl.kind != DeclKind::Func && decl.kind != DeclKind::Param;
                if ordered && decl.span.start > p {
                    continue;
                }
                if seen.insert(decl.name.clone()) {
                    out.push(d);
                }
            }
            if sc.kind == ScopeKind::Function {
                crossed_function = true;
            }
            scope = sc.parent;
        }
        out
    }

    /// The innermost scope at `p`. Scopes are created outside-in and siblings
    /// don't overlap, so the last one containing `p` is the innermost. A
    /// (still blank) line right below a block, indented like it, counts as
    /// part of it, so completion there sees the block's names.
    pub fn scope_at(&self, p: Pos) -> Option<ScopeId> {
        let mut best: Option<ScopeId> = if self.scopes.is_empty() { None } else { Some(0) };
        for (i, s) in self.scopes.iter().enumerate().skip(1) {
            let below = s.indent > 0 && p.line == s.span.end.line + 1 && p.col >= s.indent;
            if s.span.contains(p) || below {
                best = Some(i);
            }
        }
        best
    }
}

pub fn analyze(src: &str, resolver: &dyn ImportResolver) -> Analysis {
    let lexed = lex(src);
    let parsed = parse(&lexed);
    let mut diags: Vec<Diag> = lexed.diags.clone();
    diags.extend(parsed.diags.iter().cloned());
    let has_syntax_errors = !diags.is_empty();

    let params = scan_params(&lexed);
    let module = parsed.module;
    let b = {
        let mut b = Builder::new(resolver);
        b.run(&module);
        b.infer(&module);
        b.check(&module, &params);
        b.costs(&module);
        b.finish()
    };
    diags.extend(b.diags);
    for p in &params {
        if !p.in_header {
            diags.push(Diag::warning(
                p.span,
                "param-position",
                "The game only reads `# @param` lines in the comment block at the very top, before the first line of code",
            ));
        }
    }

    Analysis {
        module,
        tokens: lexed.tokens,
        comments: lexed.comments,
        lines: lexed.lines,
        diags,
        has_syntax_errors,
        decls: b.decls,
        scopes: b.scopes,
        funcs: b.funcs,
        refs: b.refs,
        params,
        imports: b.imports,
        dots: b.dots,
        loops: b.loops,
    }
}

// ---- # @param lines -----------------------------------------------------------

fn scan_params(lexed: &Lexed) -> Vec<ParamDecl> {
    let first_code = lexed.lines.iter().position(|l| l.has_code).unwrap_or(lexed.lines.len()) as u32;
    let mut out = Vec::new();
    for c in lexed.comments.iter().filter(|c| c.own_line) {
        let text = c.text.trim_start();
        let Some(rest) = text.strip_prefix("@param") else { continue };
        if !rest.starts_with(char::is_whitespace) {
            continue;
        }
        let lead = (c.text.len() - text.len()) as u32;
        let rest_trim = rest.trim_start();
        let name: String = rest_trim.chars().take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_').collect();
        if name.is_empty() {
            continue;
        }
        // Columns: `#` + leading spaces + "@param" + gap.
        let name_col = c.span.start.col + 1 + lead + 6 + (rest.len() - rest_trim.len()) as u32;
        let mut tail = rest_trim[name.len()..].trim_start();
        let mut description = String::new();
        if let Some(q) = tail.strip_prefix('"') {
            if let Some(end) = q.find('"') {
                description = q[..end].to_string();
                tail = q[end + 1..].trim_start();
            }
        }
        let mut default = None;
        let mut optional = false;
        if let Some(d) = tail.strip_prefix("default=") {
            default = Some(d.trim().to_string());
        } else if tail.starts_with("optional") {
            optional = true;
        }
        out.push(ParamDecl {
            span: Span::new(Pos::new(c.span.start.line, name_col), Pos::new(c.span.start.line, name_col + name.len() as u32)),
            name,
            description,
            default,
            optional,
            line: c.span.start.line,
            in_header: c.span.start.line < first_code,
        });
    }
    out
}

// ---- resolution -------------------------------------------------------------

struct Closed {
    name: String,
    block: &'static str,
    decl_line: u32,
    end: Pos,
    func: Option<usize>,
}

struct Unresolved {
    name: String,
    span: Span,
    scope: ScopeId,
    func: Option<usize>,
    call: bool,
    write: bool,
}

/// What the builder produced, without its borrows of the syntax tree.
struct Parts {
    decls: Vec<Decl>,
    scopes: Vec<Scope>,
    funcs: Vec<FuncInfo>,
    refs: Vec<Ref>,
    diags: Vec<Diag>,
    imports: Vec<ImportInfo>,
    dots: Vec<(Span, Ty)>,
    loops: Vec<LoopCost>,
}

struct Builder<'m> {
    resolver: &'m dyn ImportResolver,
    decls: Vec<Decl>,
    scopes: Vec<Scope>,
    funcs: Vec<FuncInfo>,
    refs: Vec<Ref>,
    diags: Vec<Diag>,
    types: HashMap<ExprId, Ty>,
    imports: Vec<ImportInfo>,
    dots: Vec<(Span, Ty)>,
    loops: Vec<LoopCost>,
    /// Name expressions -> the declaration they refer to.
    expr_decl: HashMap<ExprId, DeclId>,
    /// Name expressions that refer to a catalog function.
    expr_api: HashMap<ExprId, String>,
    /// Declaring name spans -> declaration.
    decl_at: HashMap<Pos, DeclId>,
    /// `func` name spans -> function index.
    func_at: HashMap<Pos, usize>,
    /// Functions with at least one `return <value>`.
    returns_value: HashSet<usize>,
    closed: Vec<Closed>,
    unresolved: Vec<Unresolved>,
    deferred: Vec<(usize, &'m FuncDef, ScopeId)>,
    scope: ScopeId,
    func: Option<usize>,
    /// A bare import we couldn't find may define any name.
    lenient_names: bool,
}

impl<'m> Builder<'m> {
    fn new(resolver: &'m dyn ImportResolver) -> Self {
        Builder {
            resolver,
            decls: Vec::new(),
            scopes: vec![Scope { parent: None, kind: ScopeKind::Module, span: Span::default(), indent: 0, decls: Vec::new(), func: None }],
            funcs: Vec::new(),
            refs: Vec::new(),
            diags: Vec::new(),
            types: HashMap::new(),
            imports: Vec::new(),
            dots: Vec::new(),
            loops: Vec::new(),
            expr_decl: HashMap::new(),
            expr_api: HashMap::new(),
            decl_at: HashMap::new(),
            func_at: HashMap::new(),
            returns_value: HashSet::new(),
            closed: Vec::new(),
            unresolved: Vec::new(),
            deferred: Vec::new(),
            scope: 0,
            func: None,
            lenient_names: false,
        }
    }

    fn finish(self) -> Parts {
        Parts {
            decls: self.decls,
            scopes: self.scopes,
            funcs: self.funcs,
            refs: self.refs,
            diags: self.diags,
            imports: self.imports,
            dots: self.dots,
            loops: self.loops,
        }
    }

    fn run(&mut self, module: &'m Module) {
        if let (Some(a), Some(b)) = (module.body.first(), module.body.last()) {
            self.scopes[0].span = Span::new(Pos::new(0, 0), b.span.end.max(a.span.end));
        }
        self.block(&module.body);
        // Function bodies run later, so they see every top-level name.
        let mut i = 0;
        while i < self.deferred.len() {
            let (fid, def, scope) = self.deferred[i];
            let saved = (self.scope, self.func);
            self.scope = scope;
            self.func = Some(fid);
            self.push_scope(ScopeKind::Function, def.header.to(def.body.span), def.body.span.start.col);
            for p in &def.params {
                if let Some(d) = &p.default {
                    self.expr(d, false);
                }
                self.declare(&p.name, DeclKind::Param, def.header);
            }
            self.block(&def.body.stmts);
            self.pop_scope();
            (self.scope, self.func) = saved;
            i += 1;
        }
        self.report_unresolved();
    }

    fn push_scope(&mut self, kind: ScopeKind, span: Span, indent: u32) {
        self.scopes.push(Scope { parent: Some(self.scope), kind, span, indent, decls: Vec::new(), func: self.func });
        self.scope = self.scopes.len() - 1;
    }

    fn pop_scope(&mut self) {
        let s = &self.scopes[self.scope];
        if let ScopeKind::Block(block) = s.kind {
            for &d in &s.decls {
                let decl = &self.decls[d];
                self.closed.push(Closed { name: decl.name.clone(), block, decl_line: decl.span.start.line, end: s.span.end, func: s.func });
            }
        }
        self.scope = s.parent.unwrap_or(0);
    }

    fn declare(&mut self, name: &Ident, kind: DeclKind, full: Span) -> DeclId {
        if let Some(&prev) = self.scopes[self.scope].decls.iter().find(|&&d| self.decls[d].name == name.name) {
            let p = &self.decls[prev];
            let what = if kind == DeclKind::Param && p.kind == DeclKind::Param { "parameter" } else { "name" };
            let msg =
                format!("`{}` is already declared in this scope (line {}); this {what} replaces it", name.name, p.span.start.line + 1);
            let sev = if what == "parameter" { Severity::Error } else { Severity::Warning };
            self.diags.push(Diag::new(name.span, sev, "redeclared", msg));
        }
        if let Some(f) = catalog().function(&name.name) {
            let noun = if f.category == "Language Builtins" || matches!(f.cost, Some(crate::catalog::Cost::Builtin)) {
                "builtin"
            } else {
                "API function"
            };
            let (sev, msg) = if kind == DeclKind::Func {
                (Severity::Info, format!("This function replaces the {noun} `{}()` in this script", name.name))
            } else {
                (
                    Severity::Warning,
                    format!(
                        "`{}` shadows the {noun} `{}()`: calling `{}()` here would call this {} instead",
                        name.name,
                        name.name,
                        name.name,
                        kind_noun(kind)
                    ),
                )
            };
            self.diags.push(Diag::new(name.span, sev, "shadows-api", msg));
        }
        let id = self.decls.len();
        self.decls.push(Decl {
            name: name.name.clone(),
            kind,
            span: name.span,
            full,
            scope: self.scope,
            func: None,
            import: None,
            ty: Ty::Never,
        });
        self.scopes[self.scope].decls.push(id);
        self.decl_at.insert(name.span.start, id);
        self.refs.push(Ref { span: name.span, target: Target::Decl(id) });
        id
    }

    /// Functions are visible in their whole block.
    fn hoist(&mut self, stmts: &'m [Stmt]) {
        for s in stmts {
            if let StmtKind::Func(def) = &s.kind {
                let d = self.declare(&def.name, DeclKind::Func, s.span);
                let fid = self.funcs.len();
                self.funcs.push(FuncInfo {
                    decl: d,
                    name: def.name.name.clone(),
                    params: def.params.iter().map(|p| (p.name.name.clone(), p.default_text.clone())).collect(),
                    ret: Ty::Never,
                });
                self.decls[d].func = Some(fid);
                self.func_at.insert(def.name.span.start, fid);
            }
        }
    }

    fn block(&mut self, stmts: &'m [Stmt]) {
        self.hoist(stmts);
        for s in stmts {
            self.stmt(s);
        }
    }

    fn sub_block(&mut self, name: &'static str, block: &'m Block, decl: Option<(&Ident, DeclKind)>, header: Span) {
        self.push_scope(ScopeKind::Block(name), block.span, block.span.start.col);
        if let Some((ident, kind)) = decl {
            if !ident.name.is_empty() {
                self.declare(ident, kind, header);
            }
        }
        self.block(&block.stmts);
        self.pop_scope();
    }

    fn stmt(&mut self, s: &'m Stmt) {
        match &s.kind {
            StmtKind::Var { name, value } => {
                if let Some(v) = value {
                    self.expr(v, false);
                }
                self.declare(name, DeclKind::Var, s.span);
            }
            StmtKind::Assign { target, value, .. } => {
                self.expr(value, false);
                match &target.kind {
                    ExprKind::Name(n) => self.name_use(target, n, false, true),
                    _ => self.expr(target, false),
                }
            }
            StmtKind::Expr(e) => self.expr(e, false),
            StmtKind::If { branches } => {
                for (i, b) in branches.iter().enumerate() {
                    if let Some(c) = &b.cond {
                        self.expr(c, false);
                    }
                    let name = match (i, &b.cond) {
                        (0, _) => "if",
                        (_, Some(_)) => "elif",
                        (_, None) => "else",
                    };
                    self.sub_block(name, &b.body, None, b.keyword);
                }
            }
            StmtKind::While { cond, body } => {
                self.expr(cond, false);
                self.sub_block("while", body, None, s.keyword);
            }
            StmtKind::For { var, iter, body } => {
                self.expr(iter, false);
                self.sub_block("for", body, Some((var, DeclKind::LoopVar)), s.span);
            }
            StmtKind::Func(def) => {
                let fid = self.func_at[&def.name.span.start];
                self.deferred.push((fid, def, self.scope));
            }
            StmtKind::Return(v) => {
                if let Some(v) = v {
                    self.expr(v, false);
                    if let Some(f) = self.func {
                        self.returns_value.insert(f);
                    }
                }
            }
            StmtKind::Try { body, catch_var, handler, catch_keyword } => {
                self.sub_block("try", body, None, s.keyword);
                if let Some(h) = handler {
                    let kw = catch_keyword.unwrap_or(s.keyword);
                    self.sub_block("catch", h, catch_var.as_ref().map(|v| (v, DeclKind::CatchVar)), kw);
                }
            }
            StmtKind::Render { body } => {
                // Same scope as the surrounding code.
                self.block(&body.stmts);
            }
            StmtKind::Import { path, path_span, alias } => {
                let idx = self.imports.len();
                let resolved = self.resolver.resolve(path);
                let exports = resolved.as_ref().map(|(_, text)| exports_of(text)).unwrap_or_default();
                self.imports.push(ImportInfo {
                    path: path.clone(),
                    alias: alias.as_ref().map(|a| a.name.clone()),
                    file: resolved.as_ref().map(|(p, _)| p.clone()),
                    exports,
                });
                self.refs.push(Ref { span: *path_span, target: Target::Import(idx) });
                let bind = alias.clone().or_else(|| {
                    // A bare import may bind the script's own name (`import "utils"` -> `utils`).
                    let base = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".bd").to_string();
                    let ok = base.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                        && base.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                    ok.then_some(Ident { name: base, span: *path_span })
                });
                if let Some(b) = bind {
                    let d = if alias.is_some() {
                        self.declare(&b, DeclKind::Import, s.span)
                    } else {
                        self.silent_decl(&b.name, DeclKind::Import, *path_span, s.span)
                    };
                    self.decls[d].import = Some((idx, None));
                    self.decls[d].ty = Ty::Module(idx);
                }
                if alias.is_none() {
                    // It may also work like an include: its names become ours.
                    if resolved.is_some() {
                        for (ei, e) in self.imports[idx].exports.clone().iter().enumerate() {
                            let d = self.silent_decl(&e.name, DeclKind::Imported, *path_span, s.span);
                            self.decls[d].import = Some((idx, Some(ei)));
                        }
                    } else {
                        self.lenient_names = true;
                    }
                }
            }
            StmtKind::Break | StmtKind::Continue | StmtKind::Pass => {}
        }
    }

    /// A declaration without a ref or checks (synthetic names from imports).
    fn silent_decl(&mut self, name: &str, kind: DeclKind, span: Span, full: Span) -> DeclId {
        let id = self.decls.len();
        self.decls.push(Decl { name: name.to_string(), kind, span, full, scope: self.scope, func: None, import: None, ty: Ty::Never });
        self.scopes[self.scope].decls.push(id);
        id
    }

    fn expr(&mut self, e: &'m Expr, _call: bool) {
        match &e.kind {
            ExprKind::Name(n) => self.name_use(e, n, false, false),
            ExprKind::List(items) => items.iter().for_each(|i| self.expr(i, false)),
            ExprKind::Object(entries) => entries.iter().for_each(|en| self.expr(&en.value, false)),
            ExprKind::Unary(_, x) => self.expr(x, false),
            ExprKind::Binary(_, l, r) => {
                self.expr(l, false);
                self.expr(r, false);
            }
            ExprKind::Ternary { cond, then, otherwise } => {
                self.expr(cond, false);
                self.expr(then, false);
                self.expr(otherwise, false);
            }
            ExprKind::Call { callee, args, .. } => {
                match &callee.kind {
                    ExprKind::Name(n) => self.name_use(callee, n, true, false),
                    _ => self.expr(callee, true),
                }
                args.iter().for_each(|a| self.expr(a, false));
            }
            ExprKind::Attr { obj, name, .. } => {
                if let ExprKind::Name(o) = &obj.kind {
                    if o == "Color" && self.lookup("Color").is_none() {
                        self.refs.push(Ref { span: obj.span, target: Target::Color(None) });
                        if let Some(n) = name {
                            if catalog().is_color(&n.name) {
                                self.refs.push(Ref { span: n.span, target: Target::Color(Some(n.name.clone())) });
                            } else {
                                let list = catalog().colors.join(", ");
                                self.diags.push(Diag::error(
                                    n.span,
                                    "unknown-color",
                                    format!("`Color` has no `{}`; the named colors are {list} (or use a \"#hex\" string)", n.name),
                                ));
                            }
                        }
                        return;
                    }
                }
                self.expr(obj, false);
            }
            ExprKind::Index { obj, index } => {
                self.expr(obj, false);
                self.expr(index, false);
            }
            _ => {}
        }
    }

    fn lookup(&self, name: &str) -> Option<DeclId> {
        let mut s = Some(self.scope);
        while let Some(id) = s {
            let sc = &self.scopes[id];
            if let Some(&d) = sc.decls.iter().rev().find(|&&d| self.decls[d].name == name) {
                return Some(d);
            }
            s = sc.parent;
        }
        None
    }

    fn name_use(&mut self, e: &Expr, name: &str, call: bool, write: bool) {
        if let Some(d) = self.lookup(name) {
            self.expr_decl.insert(e.id, d);
            self.refs.push(Ref { span: e.span, target: Target::Decl(d) });
            return;
        }
        if !write && catalog().function(name).is_some() {
            self.expr_api.insert(e.id, name.to_string());
            self.refs.push(Ref { span: e.span, target: Target::Api(name.to_string()) });
            return;
        }
        if name == "Color" && !write {
            self.refs.push(Ref { span: e.span, target: Target::Color(None) });
            return;
        }
        self.refs.push(Ref { span: e.span, target: Target::Unknown });
        self.unresolved.push(Unresolved { name: name.to_string(), span: e.span, scope: self.scope, func: self.func, call, write });
    }

    fn ancestors(&self, scope: ScopeId) -> Vec<ScopeId> {
        let mut out = vec![scope];
        let mut s = self.scopes[scope].parent;
        while let Some(p) = s {
            out.push(p);
            s = self.scopes[p].parent;
        }
        out
    }

    fn report_unresolved(&mut self) {
        let unresolved = std::mem::take(&mut self.unresolved);
        for u in unresolved {
            if let Some(c) = self.closed.iter().rfind(|c| c.name == u.name && c.func == u.func && c.end <= u.span.start) {
                self.diags.push(Diag::error(
                    u.span,
                    "out-of-scope",
                    format!(
                        "`{}` was declared inside the `{}` block (line {}) and isn't visible after it; declare it before the block, e.g. `var {} = none`",
                        u.name, c.block, c.decl_line + 1, u.name
                    ),
                ));
                continue;
            }
            let chain = self.ancestors(u.scope);
            if let Some(later) = self.decls.iter().find(|d| d.name == u.name && chain.contains(&d.scope) && d.span.start > u.span.start) {
                self.diags.push(Diag::error(
                    u.span,
                    "used-before-declared",
                    format!("`{}` is used before it is declared (line {})", u.name, later.span.start.line + 1),
                ));
                continue;
            }
            if self.lenient_names {
                continue;
            }
            let hint = self.suggest(&u.name, u.call);
            let msg = if u.write {
                format!("`{0}` isn't declared; declare it first with `var {0} = ...`", u.name)
            } else if u.call {
                format!("Unknown function `{}()`{hint}", u.name)
            } else {
                format!("Unknown name `{}`{hint}", u.name)
            };
            self.diags.push(Diag::error(u.span, if u.call { "unknown-function" } else { "unknown-name" }, msg));
        }
    }

    fn suggest(&self, name: &str, call: bool) -> String {
        let mut best: Option<(usize, String)> = None;
        let mut consider = |cand: &str| {
            let d = edit_distance(name, cand);
            let limit = if name.len() <= 4 { 1 } else { 2 };
            if d <= limit && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, cand.to_string()));
            }
        };
        for f in &catalog().functions {
            consider(&f.name);
        }
        for d in &self.decls {
            if !call || d.kind == DeclKind::Func {
                consider(&d.name);
            }
        }
        match best {
            Some((_, n)) if call => format!("; did you mean `{n}()`?"),
            Some((_, n)) => format!("; did you mean `{n}`?"),
            None => String::new(),
        }
    }
}

fn kind_noun(k: DeclKind) -> &'static str {
    match k {
        DeclKind::Var => "variable",
        DeclKind::Param => "parameter",
        DeclKind::Func => "function",
        DeclKind::LoopVar => "loop variable",
        DeclKind::CatchVar => "error variable",
        DeclKind::Import | DeclKind::Imported => "import",
    }
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Top-level functions and variables of an imported script.
pub fn exports_of(text: &str) -> Vec<Export> {
    let parsed = parse(&lex(text));
    let mut out = Vec::new();
    for s in &parsed.module.body {
        match &s.kind {
            StmtKind::Func(f) => out.push(Export {
                name: f.name.name.clone(),
                is_func: true,
                params: f.params.iter().map(|p| (p.name.name.clone(), p.default_text.clone())).collect(),
                span: f.name.span,
            }),
            StmtKind::Var { name, .. } => out.push(Export { name: name.name.clone(), is_func: false, params: vec![], span: name.span }),
            _ => {}
        }
    }
    out
}

// ---- type inference ---------------------------------------------------------

struct TyCx<'a> {
    decl_ty: &'a [Ty],
    func_ret: &'a [Ty],
    expr_decl: &'a HashMap<ExprId, DeclId>,
    expr_api: &'a HashMap<ExprId, String>,
    decls: &'a [Decl],
    cache: HashMap<ExprId, Ty>,
}

impl TyCx<'_> {
    fn ty(&mut self, e: &Expr) -> Ty {
        if let Some(t) = self.cache.get(&e.id) {
            return t.clone();
        }
        let t = self.compute(e);
        self.cache.insert(e.id, t.clone());
        t
    }

    fn compute(&mut self, e: &Expr) -> Ty {
        match &e.kind {
            ExprKind::Number => Ty::Number,
            ExprKind::Str(_) => Ty::String,
            ExprKind::Bool => Ty::Bool,
            ExprKind::None => Ty::None,
            ExprKind::Name(_) => {
                if let Some(&d) = self.expr_decl.get(&e.id) {
                    self.decl_ty[d].clone()
                } else if let Some(n) = self.expr_api.get(&e.id) {
                    Ty::Func(FuncRef::Api(n.clone()))
                } else {
                    Ty::Unknown
                }
            }
            ExprKind::List(items) => {
                let elem = items.iter().fold(Ty::Never, |acc, i| {
                    let t = self.ty(i);
                    Ty::union(acc, t)
                });
                Ty::list(if items.is_empty() { Ty::Unknown } else { elem })
            }
            ExprKind::Object(entries) => {
                let fields = entries.iter().map(|en| (en.key.text(), self.ty(&en.value))).collect();
                Ty::Object(Shape::Literal(fields))
            }
            ExprKind::Unary(op, x) => {
                self.ty(x);
                match op {
                    UnOp::Not => Ty::Bool,
                    UnOp::Neg | UnOp::Invert => Ty::Number,
                }
            }
            ExprKind::Binary(op, l, r) => {
                let (lt, rt) = (self.ty(l), self.ty(r));
                binary_type(*op, &lt, &rt)
            }
            ExprKind::Ternary { cond, then, otherwise } => {
                self.ty(cond);
                let (a, b) = (self.ty(then), self.ty(otherwise));
                Ty::union(a, b)
            }
            ExprKind::Call { callee, args, .. } => {
                for a in args {
                    self.ty(a);
                }
                match &callee.kind {
                    ExprKind::Name(_) => match self.ty(callee) {
                        Ty::Func(FuncRef::User(f)) => self.func_ret[f].clone(),
                        Ty::Func(FuncRef::Api(name)) => api_return(&name),
                        _ => Ty::Unknown,
                    },
                    ExprKind::Attr { obj, name: Some(name), .. } => {
                        let recv = self.ty(obj);
                        method_return(&recv, &name.name)
                    }
                    _ => {
                        self.ty(callee);
                        Ty::Unknown
                    }
                }
            }
            ExprKind::Attr { obj, name, .. } => {
                let recv = self.ty(obj);
                match name {
                    Some(n) => field_type(&recv, &n.name, self.decls),
                    None => Ty::Unknown,
                }
            }
            ExprKind::Index { obj, index } => {
                let recv = self.ty(obj);
                self.ty(index);
                match (&recv, &index.kind) {
                    (Ty::List(e), _) => (**e).clone(),
                    (Ty::String, _) => Ty::String,
                    (Ty::Object(_), ExprKind::Str(k)) => field_type(&recv, k, self.decls),
                    _ => Ty::Unknown,
                }
            }
            ExprKind::Error => Ty::Unknown,
        }
    }
}

fn binary_type(op: BinOp, l: &Ty, r: &Ty) -> Ty {
    match op {
        BinOp::Add => {
            if *l == Ty::String || *r == Ty::String {
                Ty::String
            } else if *l == Ty::Number && *r == Ty::Number {
                Ty::Number
            } else if let (Ty::List(a), Ty::List(b)) = (l, r) {
                Ty::union(Ty::List(a.clone()), Ty::List(b.clone()))
            } else {
                Ty::Unknown
            }
        }
        BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
            if op == BinOp::Mul && (*l == Ty::String || *r == Ty::String) { Ty::Unknown } else { Ty::Number }
        }
        _ => Ty::Bool,
    }
}

/// What a catalog function returns, with object shapes from its documented fields.
pub fn api_return(name: &str) -> Ty {
    let Some(f) = catalog().function(name) else { return Ty::Unknown };
    match &f.returns {
        Some(r) => Ty::from_doc(r, if f.return_props.is_empty() { None } else { Some(name) }),
        None => Ty::Unknown,
    }
}

pub fn method_return(recv: &Ty, name: &str) -> Ty {
    let recv = recv.without_none();
    let ret = |m: &CFunc| -> Ty {
        match (m.name.as_str(), &recv) {
            ("pop", Ty::List(e)) => (**e).clone(),
            _ => m.returns.as_deref().map(|r| Ty::from_doc(r, None)).unwrap_or(Ty::Unknown),
        }
    };
    match recv.kind().and_then(|k| k.receiver()) {
        Some(r) => catalog().method(r, name).map(ret).unwrap_or(Ty::Unknown),
        None => {
            // Unknown receiver: only if every variant agrees.
            let variants = catalog().methods_named(name);
            let mut types = variants.iter().map(|m| ret(m));
            match types.next() {
                Some(first) if types.all(|t| t == first) => first,
                _ => Ty::Unknown,
            }
        }
    }
}

pub fn field_type(recv: &Ty, name: &str, decls: &[Decl]) -> Ty {
    let _ = decls;
    match recv {
        Ty::Object(Shape::Api(f)) => catalog()
            .function(f)
            .and_then(|f| f.return_props.iter().find(|p| p.name == name))
            .map(|p| Ty::from_doc(&p.ty, None))
            .unwrap_or(Ty::Unknown),
        Ty::Object(Shape::Literal(fields)) => fields.iter().find(|(k, _)| k == name).map(|(_, t)| t.clone()).unwrap_or(Ty::Unknown),
        Ty::Object(Shape::Error) => match name {
            "message" => Ty::String,
            "line" => Ty::Number,
            _ => Ty::Unknown,
        },
        Ty::Union(members) => {
            let mut out = Ty::Never;
            for m in members {
                if *m == Ty::None {
                    continue;
                }
                out = Ty::union(out, field_type(m, name, decls));
            }
            if out == Ty::Never { Ty::Unknown } else { out }
        }
        _ => Ty::Unknown,
    }
}

/// The element type when looping over a value.
fn elem_type(t: &Ty) -> Ty {
    match t {
        Ty::List(e) => (**e).clone(),
        Ty::String => Ty::String,
        _ => Ty::Unknown,
    }
}

impl Builder<'_> {
    fn initial_type(&self, d: &Decl) -> Ty {
        match d.kind {
            DeclKind::Func => Ty::Func(FuncRef::User(d.func.unwrap())),
            DeclKind::Param => Ty::Unknown,
            DeclKind::CatchVar => Ty::Object(Shape::Error),
            DeclKind::Import => d.ty.clone(),
            DeclKind::Imported => match d.import {
                Some((i, Some(e))) if self.imports[i].exports[e].is_func => {
                    Ty::Func(FuncRef::Imported(i, self.imports[i].exports[e].name.clone()))
                }
                _ => Ty::Unknown,
            },
            DeclKind::Var | DeclKind::LoopVar => Ty::Never,
        }
    }

    /// `daemon_listen("auth_attempt", on_auth)`: `on_auth`'s parameter is that
    /// event's payload. A callback used for several events gets their union.
    fn callback_payloads(&self, module: &Module) -> HashMap<DeclId, Ty> {
        let mut out: HashMap<DeclId, Ty> = HashMap::new();
        module.walk_exprs(&mut |e| {
            let ExprKind::Call { callee, args, .. } = &e.kind else { return };
            if self.expr_api.get(&callee.id).map(String::as_str) != Some("daemon_listen") || args.len() < 2 {
                return;
            }
            let ExprKind::Str(event) = &args[0].kind else { return };
            let Some(ev) = catalog().event(event).filter(|ev| !ev.payload.is_empty()) else { return };
            let Some(f) = self.user_func_of(&args[args.len() - 1]) else { return };
            let first_param = self.decls.iter().position(|d| {
                d.kind == DeclKind::Param && self.scopes[d.scope].kind == ScopeKind::Function && self.scopes[d.scope].func == Some(f)
            });
            let Some(param) = first_param else { return };
            let fields = ev.payload.iter().map(|p| (p.name.clone(), Ty::from_doc(&p.ty, None))).collect();
            let t = Ty::Object(Shape::Literal(fields));
            let merged = match out.remove(&param) {
                Some(prev) => Ty::union(prev, t),
                None => t,
            };
            out.insert(param, merged);
        });
        out
    }

    fn infer(&mut self, module: &Module) {
        let mut initial: Vec<Ty> = self.decls.iter().map(|d| self.initial_type(d)).collect();
        for (d, t) in self.callback_payloads(module) {
            initial[d] = t;
        }
        let mut decl_ty = initial.clone();
        let mut func_ret = vec![Ty::Never; self.funcs.len()];
        let mut cache = HashMap::new();
        for _ in 0..12 {
            let mut next_decl = initial.clone();
            let mut next_ret = vec![Ty::Never; self.funcs.len()];
            let mut cx = TyCx {
                decl_ty: &decl_ty,
                func_ret: &func_ret,
                expr_decl: &self.expr_decl,
                expr_api: &self.expr_api,
                decls: &self.decls,
                cache: HashMap::new(),
            };
            infer_block(&module.body, None, &mut cx, &mut next_decl, &mut next_ret, &self.decl_at, &self.func_at, &self.expr_decl);
            for (f, r) in next_ret.iter_mut().enumerate() {
                if !self.returns_value.contains(&f) {
                    *r = Ty::None;
                }
            }
            cache = cx.cache;
            let done = next_decl == decl_ty && next_ret == func_ret;
            decl_ty = next_decl;
            func_ret = next_ret;
            if done {
                break;
            }
        }
        for (d, t) in self.decls.iter_mut().zip(decl_ty) {
            d.ty = t.settled();
        }
        for (f, t) in self.funcs.iter_mut().zip(func_ret) {
            f.ret = t.settled();
        }
        self.types = cache.into_iter().map(|(k, v)| (k, v.settled())).collect();
    }
}

#[allow(clippy::too_many_arguments)]
fn infer_block(
    stmts: &[Stmt],
    func: Option<usize>,
    cx: &mut TyCx,
    decl_ty: &mut [Ty],
    func_ret: &mut [Ty],
    decl_at: &HashMap<Pos, DeclId>,
    func_at: &HashMap<Pos, usize>,
    expr_decl: &HashMap<ExprId, DeclId>,
) {
    let add = |d: DeclId, t: Ty, decl_ty: &mut [Ty]| {
        decl_ty[d] = Ty::union(std::mem::replace(&mut decl_ty[d], Ty::Never), t);
    };
    for s in stmts {
        for e in s.exprs() {
            cx.ty(e);
        }
        match &s.kind {
            StmtKind::Var { name, value } => {
                if let Some(&d) = decl_at.get(&name.span.start) {
                    let t = value.as_ref().map(|v| cx.ty(v)).unwrap_or(Ty::None);
                    add(d, t, decl_ty);
                }
            }
            StmtKind::Assign { target, op, value, .. } => {
                if let (ExprKind::Name(_), Some(&d)) = (&target.kind, expr_decl.get(&target.id)) {
                    let vt = cx.ty(value);
                    let t = match op {
                        AssignOp::Set => vt,
                        AssignOp::Add => binary_type(BinOp::Add, &cx.ty(target), &vt),
                        AssignOp::Sub | AssignOp::Other => Ty::Number,
                    };
                    add(d, t, decl_ty);
                }
            }
            StmtKind::For { var, iter, .. } => {
                if let Some(&d) = decl_at.get(&var.span.start) {
                    let t = elem_type(&cx.ty(iter));
                    add(d, t, decl_ty);
                }
            }
            StmtKind::Return(Some(v)) => {
                if let Some(f) = func {
                    let t = cx.ty(v);
                    func_ret[f] = Ty::union(std::mem::replace(&mut func_ret[f], Ty::Never), t);
                }
            }
            _ => {}
        }
        let inner_func = match &s.kind {
            StmtKind::Func(def) => func_at.get(&def.name.span.start).copied(),
            _ => func,
        };
        for b in s.blocks() {
            infer_block(&b.stmts, inner_func, cx, decl_ty, func_ret, decl_at, func_at, expr_decl);
        }
    }
}

// ---- checks -----------------------------------------------------------------

fn count_list(v: &[usize]) -> String {
    match v.len() {
        0 => "no".into(),
        1 => v[0].to_string(),
        _ => {
            let (last, rest) = v.split_last().unwrap();
            format!("{} or {last}", rest.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "))
        }
    }
}

fn args_word(n: usize) -> &'static str {
    if n == 1 { "argument" } else { "arguments" }
}

impl Builder<'_> {
    fn ty(&self, e: &Expr) -> Ty {
        self.types.get(&e.id).cloned().unwrap_or(Ty::Unknown)
    }

    fn user_func_of(&self, callee: &Expr) -> Option<usize> {
        let d = self.expr_decl.get(&callee.id)?;
        if self.decls[*d].kind == DeclKind::Func { self.decls[*d].func } else { None }
    }

    fn api_of(&self, callee: &Expr) -> Option<&'static CFunc> {
        self.expr_api.get(&callee.id).and_then(|n| catalog().function(n))
    }

    fn check(&mut self, module: &Module, params: &[ParamDecl]) {
        // Where `prompt()` may stand: a statement of its own, or the whole value of an assignment.
        let mut prompt_ok: HashSet<ExprId> = HashSet::new();
        let mut renders: Vec<(&Stmt, &Block)> = Vec::new();
        let mut panel_calls: Vec<&Expr> = Vec::new();
        module.walk_stmts(&mut |s, _| match &s.kind {
            StmtKind::Expr(e) | StmtKind::Var { value: Some(e), .. } | StmtKind::Assign { value: e, op: AssignOp::Set, .. } => {
                prompt_ok.insert(e.id);
            }
            StmtKind::Render { body } => renders.push((s, body)),
            _ => {}
        });

        let mut calls: Vec<&Expr> = Vec::new();
        // Attribute accesses, with the call when they are a method call.
        let mut attrs: Vec<(&Expr, Option<&Expr>)> = Vec::new();
        let mut callees: HashSet<ExprId> = HashSet::new();
        let mut others: Vec<&Expr> = Vec::new();
        // walk_exprs visits a call before its callee.
        module.walk_exprs(&mut |e| match &e.kind {
            ExprKind::Call { callee, .. } => {
                calls.push(e);
                if let ExprKind::Attr { .. } = callee.kind {
                    attrs.push((callee, Some(e)));
                    callees.insert(callee.id);
                }
            }
            ExprKind::Attr { .. } if !callees.contains(&e.id) => attrs.push((e, None)),
            ExprKind::Binary(..) | ExprKind::Unary(..) | ExprKind::Index { .. } => others.push(e),
            _ => {}
        });

        for &call in &calls {
            self.check_call(call, params, &prompt_ok);
            if self
                .api_of(match &call.kind {
                    ExprKind::Call { callee, .. } => callee,
                    _ => unreachable!(),
                })
                .is_some_and(|f| f.name == "open_panel")
            {
                panel_calls.push(call);
            }
        }
        for &(attr, call) in &attrs {
            self.check_attr(attr, call);
        }
        for &e in &others {
            self.check_operator(e);
        }

        // render: blocks
        if !renders.is_empty() {
            let costly = self.costly_functions(module);
            for &(stmt, body) in &renders {
                self.check_render(body, &costly);
                if panel_calls.is_empty() {
                    self.diags.push(Diag::warning(
                        stmt.keyword,
                        "render-no-panel",
                        "`render:` needs an open grid panel, but this script never calls `open_panel()`",
                    ));
                } else if panel_calls.iter().all(|c| matches!(&c.kind, ExprKind::Call { args, .. } if matches!(args.first().map(|a| &a.kind), Some(ExprKind::Str(m)) if m == "log"))) {
                    self.diags.push(Diag::warning(
                        stmt.keyword,
                        "render-no-panel",
                        "`render:` draws on a grid panel, but `open_panel(\"log\")` opens a log panel",
                    ));
                }
            }
        }
    }

    fn check_call(&mut self, call: &Expr, params: &[ParamDecl], prompt_ok: &HashSet<ExprId>) {
        let ExprKind::Call { callee, args, args_span } = &call.kind else { return };
        let argc = args.len();

        if let Some(fid) = self.user_func_of(callee) {
            let f = &self.funcs[fid];
            let (req, max) = (f.required(), f.params.len());
            if argc < req || argc > max {
                let want = if req == max { format!("{req}") } else { format!("{req} to {max}") };
                let msg = format!("`{}` takes {want} {}, but this call passes {argc}", f.label(), args_word(max));
                self.diags.push(Diag::error(*args_span, "arg-count", msg));
            }
            return;
        }

        if let Some(f) = self.api_of(callee) {
            let arities = f.arities();
            if !arities.contains(&argc) {
                let max = *arities.last().unwrap_or(&0);
                self.diags.push(Diag::error(
                    *args_span,
                    "arg-count",
                    format!("`{}()` takes {} {}, but this call passes {argc}", f.name, count_list(&arities), args_word(max)),
                ));
            } else {
                for (i, a) in args.iter().enumerate() {
                    let Some(p) = f.param_at(i, argc) else { continue };
                    if let (Some(choices), ExprKind::Str(v)) = (Some(&p.choices).filter(|c| !c.is_empty()), &a.kind) {
                        if !choices.contains(v) {
                            self.diags.push(Diag::error(
                                a.span,
                                "bad-choice",
                                format!(
                                    "`{}()` has no {} \"{v}\"; use {}",
                                    f.name,
                                    p.name,
                                    choices.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", ")
                                ),
                            ));
                        }
                    }
                    if let Some(expected) = &p.ty {
                        let t = self.ty(a);
                        if !t.fits(expected) {
                            self.diags.push(Diag::warning(
                                a.span,
                                "arg-type",
                                format!("`{}()` expects {} for `{}`, but this is {}", f.name, article(expected), p.name, t.display()),
                            ));
                        }
                    }
                }
            }
            match f.name.as_str() {
                "prompt" if !prompt_ok.contains(&call.id) => self.diags.push(Diag::error(
                    call.span,
                    "prompt-position",
                    "`prompt()` only works as a statement of its own, like `var answer = prompt(\"...\")`, not inside a larger expression",
                )),
                "get_param" => self.check_get_param(args, params),
                "daemon_listen" if argc >= 2 => self.check_callback(&args[argc - 1]),
                _ => {}
            }
            return;
        }

        if let ExprKind::Name(n) = &callee.kind {
            if let Some(&d) = self.expr_decl.get(&callee.id) {
                let decl = &self.decls[d];
                let t = self.ty(callee);
                if let Some(k) = t.kind().filter(|k| *k != Kind::Func) {
                    self.diags.push(Diag::error(callee.span, "not-callable", format!("`{n}` is {} here, not a function", k.noun())));
                } else if catalog().function(n).is_some() && !matches!(decl.kind, DeclKind::Func | DeclKind::Imported) {
                    self.diags.push(Diag::warning(
                        callee.span,
                        "shadowed-call",
                        format!(
                            "This calls your {} `{n}` (line {}), not the API function `{n}()`",
                            kind_noun(decl.kind),
                            decl.span.start.line + 1
                        ),
                    ));
                }
                if let Ty::Func(FuncRef::Imported(i, name)) = &t {
                    if let Some(e) = self.imports[*i].exports.iter().find(|e| &e.name == name).cloned() {
                        self.check_import_arity(&e, argc, *args_span);
                    }
                }
            }
            return;
        }

        if let ExprKind::Attr { obj, name: Some(name), .. } = &callee.kind {
            if let Ty::Module(i) = self.ty(obj) {
                let imp = &self.imports[i];
                if imp.file.is_some() {
                    match imp.exports.iter().find(|e| e.name == name.name) {
                        Some(e) if e.is_func => {
                            let e = e.clone();
                            self.check_import_arity(&e, argc, *args_span);
                        }
                        Some(_) => {}
                        None => {
                            let file =
                                imp.file.as_ref().and_then(|f| f.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                            self.diags.push(Diag::warning(
                                name.span,
                                "unknown-member",
                                format!("{file} has no top-level function `{}`", name.name),
                            ));
                        }
                    }
                }
            }
        }
    }

    fn check_import_arity(&mut self, e: &Export, argc: usize, span: Span) {
        let req = e.params.iter().filter(|p| p.1.is_none()).count();
        let max = e.params.len();
        if e.is_func && (argc < req || argc > max) {
            let want = if req == max { format!("{req}") } else { format!("{req} to {max}") };
            self.diags.push(Diag::error(
                span,
                "arg-count",
                format!("`{}` takes {want} {}, but this call passes {argc}", label(&e.name, &e.params), args_word(max)),
            ));
        }
    }

    fn check_get_param(&mut self, args: &[Expr], params: &[ParamDecl]) {
        let Some(first) = args.first() else { return };
        let ExprKind::Str(name) = &first.kind else { return };
        self.refs.push(Ref { span: first.span, target: Target::Param(name.clone()) });
        let declared = params.iter().find(|p| &p.name == name && p.in_header);
        match (declared, args.get(1)) {
            (Some(p), Some(fallback)) => self.diags.push(Diag {
                tag: Tag::Unnecessary,
                ..Diag::warning(
                    fallback.span,
                    "param-fallback",
                    format!(
                        "This fallback never applies: `# @param {name}` (line {}) always wins. Put `default=...` on that line instead",
                        p.line + 1
                    ),
                )
            }),
            (None, None) => self.diags.push(Diag::warning(
                first.span,
                "param-missing",
                format!(
                    "No `# @param {name}` line at the top of the script, so this raises \"Required parameter '{name}' not provided\". Add the @param line, or a fallback as second argument"
                ),
            )),
            _ => {}
        }
    }

    fn check_callback(&mut self, cb: &Expr) {
        if let ExprKind::Call { callee, args, .. } = &cb.kind {
            if let (Some(_), ExprKind::Name(n)) = (self.user_func_of(callee), &callee.kind) {
                if args.is_empty() {
                    self.diags.push(Diag::error(
                        cb.span,
                        "callback-called",
                        format!("Pass the function itself (`{n}`), not `{n}()`: the parentheses call it right now and pass its result"),
                    ));
                    return;
                }
            }
        }
        if let Some(fid) = self.user_func_of(cb) {
            let f = &self.funcs[fid];
            if f.required() > 1 || f.params.is_empty() {
                let msg = format!("`{}` must take exactly one parameter (the event payload), like `func {}(payload):`", f.label(), f.name);
                self.diags.push(Diag::error(cb.span, "callback-params", msg));
            } else if self.decls[f.decl].scope != 0 {
                self.diags.push(Diag::warning(cb.span, "callback-top-level", "The callback has to be a top-level function of this script"));
            }
            return;
        }
        let t = self.ty(cb);
        let not_ours = self.api_of(cb).is_some() || t.kind().is_some_and(|k| k != Kind::Func);
        if not_ours {
            self.diags.push(Diag::error(
                cb.span,
                "callback-type",
                "The callback must be a function defined in this script, passed by name",
            ));
        }
    }

    fn check_attr(&mut self, attr: &Expr, call: Option<&Expr>) {
        let ExprKind::Attr { obj, dot, name } = &attr.kind else { return };
        // `Color.x` was handled during resolution.
        if self.refs.iter().any(|r| r.span == obj.span && matches!(r.target, Target::Color(None))) {
            return;
        }
        let recv = self.ty(obj);
        self.dots.push((*dot, recv.clone()));
        let Some(name) = name else { return };

        if let Ty::Module(i) = recv {
            self.refs.push(Ref { span: name.span, target: Target::Member { import: i, name: name.name.clone() } });
            return;
        }

        let kind = recv.kind();
        if let Some(call) = call {
            let receivers: Vec<&'static str> = match kind.and_then(|k| k.receiver()) {
                Some(r) => vec![r],
                None => catalog().methods_named(&name.name).iter().filter_map(|m| receiver_static(&m.category)).collect(),
            };
            self.refs.push(Ref { span: name.span, target: Target::Method { name: name.name.clone(), receivers } });
            match kind {
                Some(k @ (Kind::String | Kind::List)) => {
                    let r = k.receiver().unwrap();
                    match catalog().method(r, &name.name) {
                        Some(m) => {
                            // Argument count, now that the receiver is known.
                            let ExprKind::Call { args, args_span, .. } = &call.kind else { unreachable!() };
                            let ar = m.arities();
                            if !ar.contains(&args.len()) {
                                let max = *ar.last().unwrap_or(&0);
                                self.diags.push(Diag::error(
                                    *args_span,
                                    "arg-count",
                                    format!(
                                        "`.{}()` takes {} {}, but this call passes {}",
                                        m.name,
                                        count_list(&ar),
                                        args_word(max),
                                        args.len()
                                    ),
                                ));
                            }
                        }
                        None => {
                            let elsewhere: Vec<&str> = catalog().methods_named(&name.name).iter().map(|m| m.category.as_str()).collect();
                            let hint = if elsewhere.is_empty() {
                                let own: Vec<String> = catalog().methods_of(r).map(|m| format!("`{}()`", m.name)).collect();
                                format!(" (they have {})", own.join(", "))
                            } else {
                                format!(" (`{}()` is a {} method)", name.name, elsewhere.join("/"))
                            };
                            self.diags.push(Diag::error(
                                name.span,
                                "no-method",
                                format!("{} have no method `{}()`{hint}", k.plural(), name.name),
                            ));
                        }
                    }
                }
                Some(k @ (Kind::Number | Kind::Bool | Kind::None | Kind::Func)) => {
                    self.diags.push(Diag::error(
                        name.span,
                        "no-method",
                        format!("`.{}()` is called on {}, which has no methods", name.name, k.noun()),
                    ));
                }
                _ => {}
            }
        } else {
            self.refs.push(Ref { span: name.span, target: Target::Field { name: name.name.clone(), owner: recv.clone() } });
            match kind {
                Some(k @ (Kind::String | Kind::List)) => {
                    let r = k.receiver().unwrap();
                    let hint = if catalog().method(r, &name.name).is_some() {
                        format!("; call it as a method: `.{}()`", name.name)
                    } else if name.name == "length" || name.name == "len" {
                        "; use `.size()` or `len(x)`".to_string()
                    } else {
                        String::new()
                    };
                    self.diags.push(Diag::error(name.span, "no-field", format!("{} have no field `{}`{hint}", k.plural(), name.name)));
                }
                Some(k @ (Kind::Number | Kind::Bool | Kind::None | Kind::Func)) => {
                    self.diags.push(Diag::error(
                        name.span,
                        "no-field",
                        format!("`.{}` is read from {}, which has no fields", name.name, k.noun()),
                    ));
                }
                _ => {
                    if let Ty::Object(Shape::Api(f)) = recv.without_none() {
                        let props = catalog().function(&f).map(|f| f.return_props.clone()).unwrap_or_default();
                        if !props.is_empty() && !props.iter().any(|p| p.name == name.name) {
                            let names: Vec<String> = props.iter().map(|p| format!("`{}`", p.name)).collect();
                            self.diags.push(Diag::new(
                                name.span,
                                Severity::Hint,
                                "undocumented-field",
                                format!("`{f}()` results have no documented field `{}` (documented: {})", name.name, names.join(", ")),
                            ));
                        }
                    }
                }
            }
        }
    }

    fn check_operator(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Binary(op, l, r) => {
                let (lt, rt) = (self.ty(l), self.ty(r));
                let numeric = matches!(
                    op,
                    BinOp::Sub | BinOp::Div | BinOp::Mod | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr
                );
                if numeric || *op == BinOp::Mul {
                    for (side, t, x) in [("left", &lt, l), ("right", &rt, r)] {
                        if let Some(k) = t.kind() {
                            let bad = match k {
                                Kind::Number => false,
                                // `"-" * 20` may be repetition; don't guess.
                                Kind::String => *op != BinOp::Mul,
                                _ => true,
                            };
                            if bad {
                                self.diags.push(Diag::error(
                                    x.span,
                                    "operand-type",
                                    format!("`{}` needs numbers, but the {side} side is {}", op.as_str(), k.noun()),
                                ));
                            }
                        }
                    }
                } else if *op == BinOp::Add {
                    if let (Some(a), Some(b)) = (lt.kind(), rt.kind()) {
                        let ok = a == Kind::String
                            || b == Kind::String
                            || (a == Kind::Number && b == Kind::Number)
                            || (a == Kind::List && b == Kind::List);
                        if !ok {
                            self.diags.push(Diag::error(e.span, "operand-type", format!("Can't add {} and {}", a.noun(), b.noun())));
                        }
                    }
                }
            }
            ExprKind::Unary(UnOp::Neg | UnOp::Invert, x) => {
                if let Some(k) = self.ty(x).kind().filter(|k| *k != Kind::Number) {
                    self.diags.push(Diag::error(x.span, "operand-type", format!("Expected a number here, but this is {}", k.noun())));
                }
            }
            ExprKind::Index { obj, index } => {
                let (ot, it) = (self.ty(obj), self.ty(index));
                match (ot.kind(), it.kind()) {
                    (Some(k @ (Kind::List | Kind::String)), Some(ik)) if ik != Kind::Number => {
                        self.diags.push(Diag::error(
                            index.span,
                            "index-type",
                            format!("{} are indexed by number, but this index is {}", k.plural(), ik.noun()),
                        ));
                    }
                    (Some(k @ (Kind::Number | Kind::Bool | Kind::None | Kind::Func)), _) => {
                        self.diags.push(Diag::error(obj.span, "index-type", format!("Can't index {}", k.noun())));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// For each user function, the first costed API call it makes, directly
    /// or through other functions: (api name, chain of function names).
    fn costly_functions(&self, module: &Module) -> Vec<Option<(String, Vec<String>)>> {
        let mut direct: Vec<Option<String>> = vec![None; self.funcs.len()];
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); self.funcs.len()];
        module.walk_stmts(&mut |s, parents| {
            let Some(fid) = parents.iter().rev().find_map(|p| match &p.kind {
                StmtKind::Func(def) => self.func_at.get(&def.name.span.start).copied(),
                _ => None,
            }) else {
                return;
            };
            for e in s.exprs() {
                e.walk(&mut |x| {
                    if let ExprKind::Call { callee, .. } = &x.kind {
                        if let Some(f) = self.api_of(callee) {
                            if !f.render_safe() && direct[fid].is_none() {
                                direct[fid] = Some(f.name.clone());
                            }
                        } else if let Some(g) = self.user_func_of(callee) {
                            edges[fid].push(g);
                        }
                    }
                });
            }
        });
        let mut out: Vec<Option<(String, Vec<String>)>> =
            direct.iter().enumerate().map(|(i, d)| d.clone().map(|api| (api, vec![self.funcs[i].name.clone()]))).collect();
        loop {
            let mut changed = false;
            for f in 0..self.funcs.len() {
                if out[f].is_some() {
                    continue;
                }
                if let Some(g) = edges[f].iter().find(|&&g| out[g].is_some()) {
                    let (api, chain) = out[*g].clone().unwrap();
                    let mut c = vec![self.funcs[f].name.clone()];
                    c.extend(chain);
                    out[f] = Some((api, c));
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        out
    }

    fn check_render(&mut self, body: &Block, costly: &[Option<(String, Vec<String>)>]) {
        let mut found: Vec<Diag> = Vec::new();
        fn stmts<'a>(b: &'a [Stmt], out: &mut Vec<&'a Expr>) {
            for s in b {
                out.extend(s.exprs());
                if !matches!(s.kind, StmtKind::Func(_)) {
                    for blk in s.blocks() {
                        stmts(&blk.stmts, out);
                    }
                }
            }
        }
        let mut exprs = Vec::new();
        stmts(&body.stmts, &mut exprs);
        for e in exprs {
            e.walk(&mut |x| {
                let ExprKind::Call { callee, .. } = &x.kind else { return };
                if let Some(f) = self.api_of(callee) {
                    if !f.render_safe() {
                        let cost = match f.extra_ticks() {
                            0 => "costs ticks".to_string(),
                            n => format!("costs {n} extra tick{}", if n == 1 { "" } else { "s" }),
                        };
                        found.push(Diag::error(
                            callee.span,
                            "render-cost",
                            format!("`{}()` {cost}, so it can't be called inside `render:` (only free calls like `term_*()`, `get_event()`). Decide in `render:`, then call it after the block", f.name),
                        ));
                    }
                } else if let Some(g) = self.user_func_of(callee) {
                    if let Some((api, chain)) = &costly[g] {
                        let via = if chain.len() > 1 { format!(" (via {})", chain.join(" → ")) } else { String::new() };
                        found.push(Diag::error(
                            callee.span,
                            "render-cost",
                            format!("`{}()` calls `{api}()`{via}, which costs ticks, so it can't be called inside `render:`", self.funcs[g].name),
                        ));
                    }
                }
            });
        }
        self.diags.extend(found);
    }

    // ---- loop costs ---------------------------------------------------------

    fn costs(&mut self, module: &Module) {
        let mut defs: HashMap<usize, &FuncDef> = HashMap::new();
        module.walk_stmts(&mut |s, _| {
            if let StmtKind::Func(def) = &s.kind {
                if let Some(&f) = self.func_at.get(&def.name.span.start) {
                    defs.insert(f, def);
                }
            }
        });
        let mut cx = CostCx { b: self, defs, memo: HashMap::new(), visiting: HashSet::new() };
        let mut loops = Vec::new();
        module.walk_stmts(&mut |s, _| {
            let (header, body) = match &s.kind {
                StmtKind::While { cond, body } => (cond, body),
                StmtKind::For { iter, body, .. } => (iter, body),
                _ => return,
            };
            let cost = Cost::fixed(1).add(cx.expr(header)).add(cx.block(&body.stmts));
            loops.push(LoopCost { keyword: s.keyword, cost });
        });
        self.loops = loops;
    }
}

fn receiver_static(r: &str) -> Option<&'static str> {
    match r {
        "string" => Some("string"),
        "list" => Some("list"),
        "object" => Some("object"),
        _ => None,
    }
}

fn article(t: &str) -> String {
    let first = t.split(" or ").next().unwrap_or(t);
    let a = match first {
        "object" | "any" => "an",
        _ => "a",
    };
    format!("{a} {t}")
}

struct CostCx<'a, 'm> {
    b: &'a Builder<'m>,
    defs: HashMap<usize, &'a FuncDef>,
    memo: HashMap<usize, Cost>,
    visiting: HashSet<usize>,
}

impl CostCx<'_, '_> {
    /// Extra ticks of the calls in an expression (the statement baseline is counted by the caller).
    fn expr(&mut self, e: &Expr) -> Cost {
        let mut total = Cost::default();
        let mut calls: Vec<&Expr> = Vec::new();
        e.walk(&mut |x| {
            if let ExprKind::Call { callee, .. } = &x.kind {
                calls.push(callee);
            }
        });
        for callee in calls {
            if let Some(f) = self.b.api_of(callee) {
                total = total.add(Cost::fixed(f.extra_ticks()));
            } else if let Some(g) = self.b.user_func_of(callee) {
                total = total.add(self.func(g));
            }
        }
        total
    }

    fn func(&mut self, f: usize) -> Cost {
        if let Some(c) = self.memo.get(&f) {
            return *c;
        }
        if !self.visiting.insert(f) {
            return Cost { unbounded: true, ..Cost::default() };
        }
        let c = match self.defs.get(&f) {
            Some(def) => self.block(&def.body.stmts),
            None => Cost::default(),
        };
        self.visiting.remove(&f);
        self.memo.insert(f, c);
        c
    }

    fn block(&mut self, stmts: &[Stmt]) -> Cost {
        stmts.iter().fold(Cost::default(), |acc, s| acc.add(self.stmt(s)))
    }

    fn stmt(&mut self, s: &Stmt) -> Cost {
        match &s.kind {
            StmtKind::Func(_) => Cost::default(),
            StmtKind::Render { .. } => Cost::default(),
            StmtKind::If { branches } => {
                let mut checks = Cost::default();
                let mut min = u32::MAX;
                let mut max = 0;
                let mut unbounded = false;
                let mut has_else = false;
                for b in branches {
                    if let Some(c) = &b.cond {
                        checks = checks.add(Cost::fixed(1)).add(self.expr(c));
                    } else {
                        has_else = true;
                    }
                    let body = self.block(&b.body.stmts);
                    min = min.min(checks.min + body.min);
                    max = max.max(checks.max + body.max);
                    unbounded |= body.unbounded;
                }
                if !has_else {
                    min = min.min(checks.min);
                    max = max.max(checks.max);
                }
                Cost { min, max, unbounded: unbounded || checks.unbounded }
            }
            StmtKind::While { cond, body } => {
                let once = Cost::fixed(1).add(self.expr(cond));
                let _ = self.block(&body.stmts);
                Cost { unbounded: true, ..once }
            }
            StmtKind::For { iter, body, .. } => {
                let once = Cost::fixed(1).add(self.expr(iter));
                let _ = self.block(&body.stmts);
                Cost { unbounded: true, ..once }
            }
            StmtKind::Try { body, handler, .. } => {
                let b = self.block(&body.stmts);
                let h = handler.as_ref().map(|h| self.block(&h.stmts)).unwrap_or_default();
                Cost { min: b.min, max: b.max + h.max, unbounded: b.unbounded || h.unbounded }
            }
            _ => s.exprs().into_iter().fold(Cost::fixed(1), |acc, e| acc.add(self.expr(e))),
        }
    }
}

#[cfg(test)]
mod tests;
