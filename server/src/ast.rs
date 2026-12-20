//! Syntax tree for BDScript. Every node keeps its span; every expression
//! gets a unique id so analysis can attach types to it.

use crate::syntax::Span;

pub type ExprId = u32;

#[derive(Clone, Debug)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Or,
    And,
    Eq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    BitOr,
    BitXor,
    BitAnd,
    Shl,
    Shr,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl BinOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinOp::Or => "or",
            BinOp::And => "and",
            BinOp::Eq => "==",
            BinOp::NotEq => "!=",
            BinOp::Lt => "<",
            BinOp::Le => "<=",
            BinOp::Gt => ">",
            BinOp::Ge => ">=",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::BitAnd => "&",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Mod => "%",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Not,
    Neg,
    Invert,
}

#[derive(Clone, Debug)]
pub enum ObjKey {
    Str(String),
    /// A bare key: `{name: "x"}`. Not a variable reference.
    Name(String),
    Number(f64),
}

impl ObjKey {
    pub fn text(&self) -> String {
        match self {
            ObjKey::Str(s) | ObjKey::Name(s) => s.clone(),
            ObjKey::Number(n) => n.to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ObjEntry {
    pub key: ObjKey,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Name(String),
    Number,
    Str(String),
    Bool,
    None,
    List(Vec<Expr>),
    Object(Vec<ObjEntry>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    /// `cond ? then : otherwise`.
    Ternary {
        cond: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        /// From `(` to `)` (or to the last argument when `)` is missing).
        args_span: Span,
    },
    /// `obj.name`. `name` is None for a trailing dot while typing (`res.`).
    Attr {
        obj: Box<Expr>,
        dot: Span,
        name: Option<Ident>,
    },
    Index {
        obj: Box<Expr>,
        index: Box<Expr>,
    },
    /// Placeholder after a syntax error.
    Error,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub id: ExprId,
    pub kind: ExprKind,
    pub span: Span,
}

impl Expr {
    /// The callee name of a plain call like `foo(...)`.
    pub fn call_name(&self) -> Option<&str> {
        match &self.kind {
            ExprKind::Call { callee, .. } => match &callee.kind {
                ExprKind::Name(n) => Some(n),
                _ => None,
            },
            _ => None,
        }
    }

    /// Calls `f` for this expression and every sub-expression, outer first.
    pub fn walk<'a>(&'a self, f: &mut dyn FnMut(&'a Expr)) {
        f(self);
        match &self.kind {
            ExprKind::List(items) => items.iter().for_each(|e| e.walk(f)),
            ExprKind::Object(entries) => entries.iter().for_each(|e| e.value.walk(f)),
            ExprKind::Unary(_, e) => e.walk(f),
            ExprKind::Binary(_, l, r) => {
                l.walk(f);
                r.walk(f);
            }
            ExprKind::Ternary { cond, then, otherwise } => {
                cond.walk(f);
                then.walk(f);
                otherwise.walk(f);
            }
            ExprKind::Call { callee, args, .. } => {
                callee.walk(f);
                args.iter().for_each(|e| e.walk(f));
            }
            ExprKind::Attr { obj, .. } => obj.walk(f),
            ExprKind::Index { obj, index } => {
                obj.walk(f);
                index.walk(f);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    /// `*=`, `/=`, `%=`: parsed so the rest of the line still analyses, but
    /// reported, since the language only has `+=` and `-=`.
    Other,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: Ident,
    pub default: Option<Expr>,
    /// The default as written, for signatures.
    pub default_text: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    /// From the first to the last statement.
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct IfBranch {
    pub keyword: Span,
    /// None for `else`.
    pub cond: Option<Expr>,
    pub body: Block,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Var { name: Ident, value: Option<Expr> },
    Assign { target: Expr, op: AssignOp, value: Expr },
    Expr(Expr),
    If { branches: Vec<IfBranch> },
    While { cond: Expr, body: Block },
    For { var: Ident, iter: Expr, body: Block },
    Func(FuncDef),
    Return(Option<Expr>),
    Break,
    Continue,
    Pass,
    Try { body: Block, catch_keyword: Option<Span>, catch_var: Option<Ident>, handler: Option<Block> },
    Render { body: Block },
    Import { path: String, path_span: Span, alias: Option<Ident> },
}

#[derive(Clone, Debug)]
pub struct FuncDef {
    pub name: Ident,
    pub params: Vec<Param>,
    pub body: Block,
    /// `func name(params):`
    pub header: Span,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    /// The whole statement including any block.
    pub span: Span,
    /// The statement's first keyword or token.
    pub keyword: Span,
}

impl Stmt {
    /// Child blocks, in source order.
    pub fn blocks(&self) -> Vec<&Block> {
        match &self.kind {
            StmtKind::If { branches } => branches.iter().map(|b| &b.body).collect(),
            StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Render { body } => vec![body],
            StmtKind::Func(f) => vec![&f.body],
            StmtKind::Try { body, handler, .. } => {
                let mut v = vec![body];
                if let Some(h) = handler {
                    v.push(h);
                }
                v
            }
            _ => vec![],
        }
    }

    /// Expressions that belong to the statement itself (not its blocks).
    pub fn exprs(&self) -> Vec<&Expr> {
        match &self.kind {
            StmtKind::Var { value, .. } => value.iter().collect(),
            StmtKind::Assign { target, value, .. } => vec![target, value],
            StmtKind::Expr(e) => vec![e],
            StmtKind::If { branches } => branches.iter().filter_map(|b| b.cond.as_ref()).collect(),
            StmtKind::While { cond, .. } => vec![cond],
            StmtKind::For { iter, .. } => vec![iter],
            StmtKind::Func(f) => f.params.iter().filter_map(|p| p.default.as_ref()).collect(),
            StmtKind::Return(v) => v.iter().collect(),
            _ => vec![],
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Module {
    pub body: Vec<Stmt>,
}

impl Module {
    /// Every statement, depth first, with the chain of enclosing statements.
    pub fn walk_stmts<'a>(&'a self, f: &mut dyn FnMut(&'a Stmt, &[&'a Stmt])) {
        fn go<'a>(stmts: &'a [Stmt], parents: &mut Vec<&'a Stmt>, f: &mut dyn FnMut(&'a Stmt, &[&'a Stmt])) {
            for s in stmts {
                f(s, parents);
                parents.push(s);
                for b in s.blocks() {
                    go(&b.stmts, parents, f);
                }
                parents.pop();
            }
        }
        go(&self.body, &mut Vec::new(), f);
    }

    /// Every expression in the module, outer first.
    pub fn walk_exprs<'a>(&'a self, f: &mut dyn FnMut(&'a Expr)) {
        self.walk_stmts(&mut |s, _| {
            for e in s.exprs() {
                e.walk(f);
            }
        });
    }
}

/// The span from `a` to the end of `b`, or just `a`.
pub fn join(a: Span, b: Option<Span>) -> Span {
    match b {
        Some(b) => a.to(b),
        None => a,
    }
}
