//! Recursive-descent parser. Recovers at the end of each line, so one bad
//! statement does not hide the rest of the file from analysis.

use crate::ast::*;
use crate::syntax::{Diag, Kw, Lexed, Op, Pos, Span, Tok, Token};

pub struct Parsed {
    pub module: Module,
    pub diags: Vec<Diag>,
}

pub fn parse(lexed: &Lexed) -> Parsed {
    let mut p = Parser { toks: &lexed.tokens, pos: 0, diags: Vec::new(), next_id: 0 };
    let mut body = Vec::new();
    while !p.at_eof() {
        p.statement_into(&mut body);
    }
    Parsed { module: Module { body }, diags: p.diags }
}

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    diags: Vec<Diag>,
    next_id: ExprId,
}

/// A parse failure; the diagnostic is already recorded.
struct Bail;
type PResult<T> = Result<T, Bail>;

impl<'a> Parser<'a> {
    // ---- token helpers --------------------------------------------------

    fn peek(&self) -> &'a Token {
        &self.toks[self.pos.min(self.toks.len() - 1)]
    }
    fn peek_at(&self, n: usize) -> &'a Token {
        &self.toks[(self.pos + n).min(self.toks.len() - 1)]
    }
    fn prev_end(&self) -> Pos {
        if self.pos == 0 { Pos::default() } else { self.toks[self.pos - 1].span.end }
    }
    fn bump(&mut self) -> &'a Token {
        let t = self.peek();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn at_eof(&self) -> bool {
        self.peek().tok == Tok::Eof
    }
    fn at_op(&self, op: Op) -> bool {
        self.peek().is_op(op)
    }
    fn at_kw(&self, kw: Kw) -> bool {
        self.peek().is_kw(kw)
    }
    fn eat_op(&mut self, op: Op) -> Option<Span> {
        if self.at_op(op) { Some(self.bump().span) } else { None }
    }
    fn at_line_end(&self) -> bool {
        matches!(self.peek().tok, Tok::Newline | Tok::Dedent | Tok::Eof)
    }
    fn id(&mut self) -> ExprId {
        self.next_id += 1;
        self.next_id - 1
    }
    fn expr(&mut self, kind: ExprKind, span: Span) -> Expr {
        Expr { id: self.id(), kind, span }
    }
    fn error(&mut self, span: Span, msg: impl Into<String>) -> Bail {
        self.diags.push(Diag::error(span, "syntax", msg));
        Bail
    }
    fn expected(&mut self, what: &str) -> Bail {
        let t = self.peek();
        let span = if matches!(t.tok, Tok::Newline | Tok::Dedent | Tok::Eof | Tok::Indent) { Span::at(self.prev_end()) } else { t.span };
        let found = t.describe();
        self.error(span, format!("Expected {what}, found {found}"))
    }
    fn expect_op(&mut self, op: Op, what: &str) -> PResult<Span> {
        match self.eat_op(op) {
            Some(s) => Ok(s),
            None => Err(self.expected(what)),
        }
    }
    fn ident(&mut self, what: &str) -> PResult<Ident> {
        match &self.peek().tok {
            Tok::Name(n) => {
                let t = self.bump();
                Ok(Ident { name: n.clone(), span: t.span })
            }
            Tok::Kw(k) if !matches!(k, Kw::True | Kw::False | Kw::None) => {
                let span = self.peek().span;
                Err(self.error(span, format!("`{}` is a keyword and can't be used as {what}", k.as_str())))
            }
            _ => Err(self.expected(what)),
        }
    }

    /// Skip the rest of the logical line (and an indented block after it).
    fn recover_line(&mut self) {
        while !matches!(self.peek().tok, Tok::Newline | Tok::Eof | Tok::Dedent) {
            self.bump();
        }
        if self.peek().tok == Tok::Newline {
            self.bump();
        }
    }

    // ---- statements -----------------------------------------------------

    /// Parse one statement (or a `;`-separated line of them) into `out`.
    fn statement_into(&mut self, out: &mut Vec<Stmt>) {
        match self.peek().tok {
            Tok::Newline => {
                self.bump();
                return;
            }
            Tok::Dedent => {
                // Only at top level after a bad dedent; nothing to close.
                self.bump();
                return;
            }
            Tok::Indent => {
                let span = self.peek().span;
                self.diags.push(Diag::error(span, "syntax", "Unexpected indentation"));
                self.bump();
                // Keep the block's statements so they are still analysed.
                while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                    self.statement_into(out);
                }
                self.eat_dedent();
                return;
            }
            _ => {}
        }
        let compound = match self.peek().tok {
            Tok::Kw(Kw::If | Kw::While | Kw::For | Kw::Func | Kw::Try) => true,
            Tok::Kw(Kw::Elif | Kw::Else | Kw::Catch) => true,
            Tok::Name(ref n) if n == "render" && self.peek_at(1).is_op(Op::Colon) => true,
            _ => false,
        };
        if compound {
            if let Some(s) = self.compound() {
                out.push(s);
            }
            return;
        }
        // Simple statements, optionally separated by `;`.
        loop {
            match self.simple() {
                Ok(s) => out.push(s),
                Err(Bail) => {
                    self.recover_line();
                    return;
                }
            }
            if self.eat_op(Op::Semicolon).is_some() {
                if self.at_line_end() {
                    break;
                }
                continue;
            }
            break;
        }
        self.end_of_line();
    }

    fn end_of_line(&mut self) {
        match self.peek().tok {
            Tok::Newline => {
                self.bump();
            }
            Tok::Dedent | Tok::Eof => {}
            _ => {
                let t = self.peek();
                let found = t.describe();
                self.diags.push(Diag::error(t.span, "syntax", format!("Expected the end of the line, found {found}")));
                self.recover_line();
            }
        }
    }

    fn eat_dedent(&mut self) {
        if self.peek().tok == Tok::Dedent {
            self.bump();
        }
    }

    fn simple(&mut self) -> PResult<Stmt> {
        let start = self.peek().span;
        match self.peek().tok {
            Tok::Kw(Kw::Var) => {
                self.bump();
                let name = self.ident("a variable name")?;
                let value = if self.eat_op(Op::Assign).is_some() {
                    Some(self.expression()?)
                } else if self.at_line_end() || self.at_op(Op::Semicolon) {
                    None
                } else {
                    return Err(self.expected("`=`"));
                };
                let end = value.as_ref().map(|v| v.span).unwrap_or(name.span);
                Ok(Stmt { kind: StmtKind::Var { name, value }, span: start.to(end), keyword: start })
            }
            Tok::Kw(Kw::Return) => {
                self.bump();
                let value = if self.at_line_end() || self.at_op(Op::Semicolon) { None } else { Some(self.expression()?) };
                let span = join(start, value.as_ref().map(|v| v.span));
                Ok(Stmt { kind: StmtKind::Return(value), span, keyword: start })
            }
            Tok::Kw(Kw::Break) => self.keyword_stmt(StmtKind::Break),
            Tok::Kw(Kw::Continue) => self.keyword_stmt(StmtKind::Continue),
            Tok::Kw(Kw::Pass) => self.keyword_stmt(StmtKind::Pass),
            Tok::Kw(Kw::Import) => {
                self.bump();
                let (path, path_span) = match &self.peek().tok {
                    Tok::Str(s) => {
                        let t = self.bump();
                        (s.clone(), t.span)
                    }
                    _ => return Err(self.expected("a script name in quotes, like `import \"utils\"`")),
                };
                let alias = if self.at_kw(Kw::As) {
                    self.bump();
                    Some(self.ident("a name after `as`")?)
                } else {
                    None
                };
                let end = alias.as_ref().map(|a| a.span).unwrap_or(path_span);
                Ok(Stmt { kind: StmtKind::Import { path, path_span, alias }, span: start.to(end), keyword: start })
            }
            _ => {
                let target = self.expression()?;
                let op = match self.peek().tok {
                    Tok::Op(Op::Assign) => Some(AssignOp::Set),
                    Tok::Op(Op::PlusEq) => Some(AssignOp::Add),
                    Tok::Op(Op::MinusEq) => Some(AssignOp::Sub),
                    Tok::Op(Op::StarEq | Op::SlashEq | Op::PercentEq) => Some(AssignOp::Other),
                    _ => None,
                };
                let Some(op) = op else {
                    let span = target.span;
                    return Ok(Stmt { kind: StmtKind::Expr(target), span, keyword: span });
                };
                let op_span = self.bump().span;
                if op == AssignOp::Other {
                    self.diags.push(Diag::error(op_span, "syntax", "BDScript only has `+=` and `-=`; write `x = x * y` instead"));
                }
                if !matches!(target.kind, ExprKind::Name(_) | ExprKind::Attr { .. } | ExprKind::Index { .. } | ExprKind::Error) {
                    self.diags.push(Diag::error(
                        target.span,
                        "syntax",
                        "Can't assign to this; assign to a variable, `x.field` or `x[index]`",
                    ));
                }
                let value = self.expression()?;
                let span = target.span.to(value.span);
                Ok(Stmt { kind: StmtKind::Assign { target, op, value }, span, keyword: span })
            }
        }
    }

    fn keyword_stmt(&mut self, kind: StmtKind) -> PResult<Stmt> {
        let span = self.bump().span;
        Ok(Stmt { kind, span, keyword: span })
    }

    /// `:` then an indented block (or one simple statement on the same line).
    fn block(&mut self, header_ok: bool) -> Block {
        if !header_ok {
            // The header had an error: skip to its colon or line end.
            while !matches!(self.peek().tok, Tok::Newline | Tok::Eof | Tok::Dedent) && !self.at_op(Op::Colon) {
                self.bump();
            }
        }
        if self.eat_op(Op::Colon).is_none() && header_ok {
            let _ = self.expected("`:`");
            while !matches!(self.peek().tok, Tok::Newline | Tok::Eof | Tok::Dedent) {
                self.bump();
            }
        }
        if !matches!(self.peek().tok, Tok::Newline | Tok::Eof | Tok::Dedent) {
            // `if x: return` on one line.
            let mut stmts = Vec::new();
            self.statement_into(&mut stmts);
            let span = stmts.first().map(|s| s.span.to(stmts.last().unwrap().span)).unwrap_or_default();
            return Block { stmts, span };
        }
        if self.peek().tok == Tok::Newline {
            self.bump();
        }
        if self.peek().tok != Tok::Indent {
            let at = Span::at(self.prev_end());
            self.diags.push(Diag::error(at, "syntax", "Expected an indented block after `:`"));
            return Block { stmts: Vec::new(), span: at };
        }
        self.bump();
        let mut stmts = Vec::new();
        while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
            self.statement_into(&mut stmts);
        }
        self.eat_dedent();
        let span = match (stmts.first(), stmts.last()) {
            (Some(a), Some(b)) => a.span.to(b.span),
            _ => Span::at(self.prev_end()),
        };
        Block { stmts, span }
    }

    fn compound(&mut self) -> Option<Stmt> {
        let kw = self.peek().clone();
        let start = kw.span;
        match kw.tok {
            Tok::Kw(Kw::If) => {
                let mut branches = Vec::new();
                self.bump();
                let cond = self.expression().ok();
                let ok = cond.is_some();
                let body = self.block(ok);
                branches.push(IfBranch { keyword: start, cond: Some(cond.unwrap_or_else(|| self.error_expr(start))), body });
                loop {
                    if self.at_kw(Kw::Elif) {
                        let k = self.bump().span;
                        let cond = self.expression().ok();
                        let ok = cond.is_some();
                        let body = self.block(ok);
                        branches.push(IfBranch { keyword: k, cond: Some(cond.unwrap_or_else(|| self.error_expr(k))), body });
                    } else if self.at_kw(Kw::Else) {
                        let k = self.bump().span;
                        let body = self.block(true);
                        branches.push(IfBranch { keyword: k, cond: None, body });
                        break;
                    } else {
                        break;
                    }
                }
                let end = branches.last().map(|b| b.body.span).unwrap_or(start);
                Some(Stmt { kind: StmtKind::If { branches }, span: start.to(end), keyword: start })
            }
            Tok::Kw(Kw::Elif | Kw::Else) => {
                let name = if kw.is_kw(Kw::Elif) { "elif" } else { "else" };
                self.diags.push(Diag::error(start, "syntax", format!("`{name}` without a matching `if` before it")));
                self.bump();
                if name == "elif" {
                    let _ = self.expression();
                }
                let body = self.block(true);
                // Keep the body for analysis, as a plain block.
                Some(Stmt {
                    kind: StmtKind::If { branches: vec![IfBranch { keyword: start, cond: None, body: body.clone() }] },
                    span: start.to(body.span),
                    keyword: start,
                })
            }
            Tok::Kw(Kw::Catch) => {
                self.diags.push(Diag::error(start, "syntax", "`catch` without a `try` before it"));
                self.bump();
                let catch_var = if self.at_op(Op::Colon) { None } else { self.ident("a name for the error").ok() };
                let body = self.block(true);
                Some(Stmt {
                    kind: StmtKind::Try {
                        body: Block { stmts: vec![], span: start },
                        catch_keyword: Some(start),
                        catch_var,
                        handler: Some(body.clone()),
                    },
                    span: start.to(body.span),
                    keyword: start,
                })
            }
            Tok::Kw(Kw::While) => {
                self.bump();
                let cond = self.expression().ok();
                let ok = cond.is_some();
                let body = self.block(ok);
                let cond = cond.unwrap_or_else(|| self.error_expr(start));
                Some(Stmt { span: start.to(body.span), kind: StmtKind::While { cond, body }, keyword: start })
            }
            Tok::Kw(Kw::For) => {
                self.bump();
                let header = (|| -> PResult<(Ident, Expr)> {
                    let var = self.ident("a loop variable name")?;
                    if !self.at_kw(Kw::In) {
                        return Err(self.expected("`in`"));
                    }
                    self.bump();
                    let iter = self.expression()?;
                    Ok((var, iter))
                })();
                let ok = header.is_ok();
                let body = self.block(ok);
                let (var, iter) = header.unwrap_or_else(|_| (Ident { name: String::new(), span: start }, self.error_expr(start)));
                Some(Stmt { span: start.to(body.span), kind: StmtKind::For { var, iter, body }, keyword: start })
            }
            Tok::Kw(Kw::Func) => {
                self.bump();
                let header = (|| -> PResult<(Ident, Vec<Param>)> {
                    let name = self.ident("a function name")?;
                    self.expect_op(Op::LParen, "`(`")?;
                    let mut params = Vec::new();
                    while !self.at_op(Op::RParen) {
                        let pname = self.ident("a parameter name")?;
                        let (default, default_text) = if self.eat_op(Op::Assign).is_some() {
                            let from = self.pos;
                            let e = self.expression()?;
                            (Some(e), Some(self.source_text(from)))
                        } else {
                            (None, None)
                        };
                        if default.is_none() && params.iter().any(|p: &Param| p.default.is_some()) {
                            self.diags.push(Diag::error(
                                pname.span,
                                "syntax",
                                "A parameter without a default can't follow one with a default",
                            ));
                        }
                        params.push(Param { name: pname, default, default_text });
                        if self.eat_op(Op::Comma).is_none() {
                            break;
                        }
                    }
                    self.expect_op(Op::RParen, "`)` or `,`")?;
                    Ok((name, params))
                })();
                let header_end = self.prev_end();
                let ok = header.is_ok();
                let body = self.block(ok);
                match header {
                    Ok((name, params)) => Some(Stmt {
                        span: start.to(body.span),
                        kind: StmtKind::Func(FuncDef { name, params, header: Span::new(start.start, header_end), body }),
                        keyword: start,
                    }),
                    Err(_) => None,
                }
            }
            Tok::Kw(Kw::Try) => {
                self.bump();
                let body = self.block(true);
                let (catch_keyword, catch_var, handler) = if self.at_kw(Kw::Catch) {
                    let k = self.bump().span;
                    let var = if self.at_op(Op::Colon) { None } else { self.ident("a name for the error, like `catch e:`").ok() };
                    let ok = var.is_some() || self.at_op(Op::Colon);
                    let h = self.block(ok);
                    (Some(k), var, Some(h))
                } else {
                    self.diags.push(Diag::error(start, "syntax", "`try` needs a `catch e:` block after it"));
                    (None, None, None)
                };
                let end = handler.as_ref().map(|h| h.span).unwrap_or(body.span);
                Some(Stmt { kind: StmtKind::Try { body, catch_keyword, catch_var, handler }, span: start.to(end), keyword: start })
            }
            Tok::Name(_) => {
                // render:
                self.bump();
                let body = self.block(true);
                Some(Stmt { span: start.to(body.span), kind: StmtKind::Render { body }, keyword: start })
            }
            _ => None,
        }
    }

    fn error_expr(&mut self, at: Span) -> Expr {
        self.expr(ExprKind::Error, at)
    }

    /// Source text of tokens from index `from` to the current position, rebuilt
    /// from token spans (single-line defaults only need this).
    fn source_text(&self, from: usize) -> String {
        let mut s = String::new();
        let mut last: Option<Pos> = None;
        for t in &self.toks[from..self.pos] {
            if let Some(l) = last {
                if t.span.start > l {
                    s.push(' ');
                }
            }
            s.push_str(&match &t.tok {
                Tok::Name(n) => n.clone(),
                Tok::Number(n) => fmt_num(*n),
                Tok::Str(v) => format!("{v:?}"),
                Tok::Kw(k) => k.as_str().to_string(),
                Tok::Op(o) => o.as_str().to_string(),
                _ => String::new(),
            });
            last = Some(t.span.end);
        }
        s
    }

    // ---- expressions ----------------------------------------------------

    fn expression(&mut self) -> PResult<Expr> {
        let e = self.ternary()?;
        if self.at_kw(Kw::In) {
            let span = self.peek().span;
            self.diags.push(Diag::error(
                span,
                "syntax",
                "BDScript has no `in` operator outside `for`; use `list.contains(x)` or `text.contains(x)`",
            ));
            self.bump();
            let _ = self.or_expr();
        }
        Ok(e)
    }

    fn binary_level(&mut self, next: fn(&mut Self) -> PResult<Expr>, ops: &[(Tok, BinOp)]) -> PResult<Expr> {
        let mut left = next(self)?;
        loop {
            let tok = &self.peek().tok;
            let Some((_, op)) = ops.iter().find(|(t, _)| t == tok) else { break };
            let op = *op;
            self.bump();
            let right = next(self)?;
            let span = left.span.to(right.span);
            left = self.expr(ExprKind::Binary(op, Box::new(left), Box::new(right)), span);
        }
        Ok(left)
    }

    /// `cond ? then : otherwise`. Binds looser than `or`, as in the game's own
    /// parser, and nests to the right: `a ? b : c ? d : e`.
    fn ternary(&mut self) -> PResult<Expr> {
        let cond = self.or_expr()?;
        if self.eat_op(Op::Question).is_none() {
            return Ok(cond);
        }
        let then = self.ternary()?;
        self.expect_op(Op::Colon, "`:` (a `?` needs both branches: `x ? a : b`)")?;
        let otherwise = self.ternary()?;
        let span = cond.span.to(otherwise.span);
        Ok(self.expr(ExprKind::Ternary { cond: Box::new(cond), then: Box::new(then), otherwise: Box::new(otherwise) }, span))
    }

    fn or_expr(&mut self) -> PResult<Expr> {
        self.binary_level(Self::and_expr, &[(Tok::Kw(Kw::Or), BinOp::Or)])
    }
    fn and_expr(&mut self) -> PResult<Expr> {
        self.binary_level(Self::not_expr, &[(Tok::Kw(Kw::And), BinOp::And)])
    }
    fn not_expr(&mut self) -> PResult<Expr> {
        if self.at_kw(Kw::Not) {
            let start = self.bump().span;
            let e = self.not_expr()?;
            let span = start.to(e.span);
            return Ok(self.expr(ExprKind::Unary(UnOp::Not, Box::new(e)), span));
        }
        self.comparison()
    }
    fn comparison(&mut self) -> PResult<Expr> {
        self.binary_level(
            Self::bit_or,
            &[
                (Tok::Op(Op::EqEq), BinOp::Eq),
                (Tok::Op(Op::NotEq), BinOp::NotEq),
                (Tok::Op(Op::Lt), BinOp::Lt),
                (Tok::Op(Op::Le), BinOp::Le),
                (Tok::Op(Op::Gt), BinOp::Gt),
                (Tok::Op(Op::Ge), BinOp::Ge),
            ],
        )
    }
    fn bit_or(&mut self) -> PResult<Expr> {
        self.binary_level(Self::bit_xor, &[(Tok::Op(Op::Pipe), BinOp::BitOr)])
    }
    fn bit_xor(&mut self) -> PResult<Expr> {
        self.binary_level(Self::bit_and, &[(Tok::Op(Op::Caret), BinOp::BitXor)])
    }
    fn bit_and(&mut self) -> PResult<Expr> {
        self.binary_level(Self::shift, &[(Tok::Op(Op::Amp), BinOp::BitAnd)])
    }
    fn shift(&mut self) -> PResult<Expr> {
        self.binary_level(Self::arith, &[(Tok::Op(Op::Shl), BinOp::Shl), (Tok::Op(Op::Shr), BinOp::Shr)])
    }
    fn arith(&mut self) -> PResult<Expr> {
        self.binary_level(Self::term, &[(Tok::Op(Op::Plus), BinOp::Add), (Tok::Op(Op::Minus), BinOp::Sub)])
    }
    fn term(&mut self) -> PResult<Expr> {
        self.binary_level(
            Self::unary,
            &[(Tok::Op(Op::Star), BinOp::Mul), (Tok::Op(Op::Slash), BinOp::Div), (Tok::Op(Op::Percent), BinOp::Mod)],
        )
    }
    fn unary(&mut self) -> PResult<Expr> {
        let op = match self.peek().tok {
            Tok::Op(Op::Minus) => Some(UnOp::Neg),
            Tok::Op(Op::Tilde) => Some(UnOp::Invert),
            _ => None,
        };
        if let Some(op) = op {
            let start = self.bump().span;
            let e = self.unary()?;
            let span = start.to(e.span);
            return Ok(self.expr(ExprKind::Unary(op, Box::new(e)), span));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> PResult<Expr> {
        let mut e = self.atom()?;
        loop {
            if let Some(open) = self.eat_op(Op::LParen) {
                let mut args = Vec::new();
                let mut close = None;
                loop {
                    if let Some(c) = self.eat_op(Op::RParen) {
                        close = Some(c);
                        break;
                    }
                    if self.at_line_end() {
                        break;
                    }
                    args.push(self.expression()?);
                    if self.eat_op(Op::Comma).is_none() {
                        match self.eat_op(Op::RParen) {
                            Some(c) => close = Some(c),
                            None => return Err(self.expected("`,` or `)`")),
                        }
                        break;
                    }
                }
                let end = close.unwrap_or_else(|| Span::at(self.prev_end()));
                let span = e.span.to(end);
                e = self.expr(ExprKind::Call { callee: Box::new(e), args, args_span: open.to(end) }, span);
            } else if let Some(open) = self.eat_op(Op::LBracket) {
                let index = self.expression()?;
                let close = self.expect_op(Op::RBracket, "`]`")?;
                let _ = open;
                let span = e.span.to(close);
                e = self.expr(ExprKind::Index { obj: Box::new(e), index: Box::new(index) }, span);
            } else if let Some(dot) = self.eat_op(Op::Dot) {
                let name = match &self.peek().tok {
                    Tok::Name(n) => {
                        let t = self.bump();
                        Some(Ident { name: n.clone(), span: t.span })
                    }
                    // Keywords are fine as field names: `e.line`, `x.type`.
                    Tok::Kw(k) => {
                        let t = self.bump();
                        Some(Ident { name: k.as_str().to_string(), span: t.span })
                    }
                    _ => None,
                };
                let span = e.span.to(name.as_ref().map(|n| n.span).unwrap_or(dot));
                let missing = name.is_none();
                e = self.expr(ExprKind::Attr { obj: Box::new(e), dot, name }, span);
                if missing {
                    self.diags.push(Diag::error(dot, "syntax", "Expected a name after `.`"));
                    return Ok(e);
                }
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn atom(&mut self) -> PResult<Expr> {
        let t = self.peek();
        let span = t.span;
        let kind = match &t.tok {
            Tok::Name(n) => ExprKind::Name(n.clone()),
            Tok::Number(_) => ExprKind::Number,
            Tok::Str(s) => ExprKind::Str(s.clone()),
            Tok::Kw(Kw::True) => ExprKind::Bool,
            Tok::Kw(Kw::False) => ExprKind::Bool,
            Tok::Kw(Kw::None) => ExprKind::None,
            Tok::Op(Op::LParen) => {
                self.bump();
                let inner = self.expression()?;
                let close = self.expect_op(Op::RParen, "`)`")?;
                // Keep the inner node (with the parens' span for hover ranges).
                return Ok(Expr { span: span.to(close), ..inner });
            }
            Tok::Op(Op::LBracket) => {
                self.bump();
                let mut items = Vec::new();
                while !self.at_op(Op::RBracket) {
                    items.push(self.expression()?);
                    if self.eat_op(Op::Comma).is_none() {
                        break;
                    }
                }
                let close = self.expect_op(Op::RBracket, "`,` or `]`")?;
                return Ok(self.expr(ExprKind::List(items), span.to(close)));
            }
            Tok::Op(Op::LBrace) => {
                self.bump();
                let mut entries = Vec::new();
                while !self.at_op(Op::RBrace) {
                    let kt = self.peek();
                    let key = match &kt.tok {
                        Tok::Str(s) => ObjKey::Str(s.clone()),
                        Tok::Name(n) => ObjKey::Name(n.clone()),
                        Tok::Kw(k) => ObjKey::Name(k.as_str().to_string()),
                        Tok::Number(n) => ObjKey::Number(*n),
                        _ => return Err(self.expected("a key")),
                    };
                    self.bump();
                    self.expect_op(Op::Colon, "`:` after the key")?;
                    let value = self.expression()?;
                    entries.push(ObjEntry { key, value });
                    if self.eat_op(Op::Comma).is_none() {
                        break;
                    }
                }
                let close = self.expect_op(Op::RBrace, "`,` or `}`")?;
                return Ok(self.expr(ExprKind::Object(entries), span.to(close)));
            }
            _ => return Err(self.expected("an expression")),
        };
        self.bump();
        Ok(self.expr(kind, span))
    }
}

pub fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { n.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::lex;

    fn parse_src(src: &str) -> Parsed {
        parse(&lex(src))
    }

    fn errors(src: &str) -> Vec<String> {
        let l = lex(src);
        let p = parse(&l);
        l.diags.iter().chain(p.diags.iter()).map(|d| format!("{}:{} {}", d.span.start.line + 1, d.span.start.col, d.message)).collect()
    }

    #[test]
    fn parses_sample_without_errors() {
        let src = include_str!("../../examples/sample.bd");
        let errs = errors(src);
        // The sample ends with a deliberately unterminated string.
        assert_eq!(errs.len(), 1, "{errs:#?}");
        assert!(errs[0].contains("never closed"));
    }

    #[test]
    fn statements_and_blocks() {
        let p = parse_src(
            "func f(a, b=10):\n    if a:\n        return b\n    elif b:\n        pass\n    else:\n        return\nvar x = f(1)\n",
        );
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert_eq!(p.module.body.len(), 2);
        let StmtKind::Func(f) = &p.module.body[0].kind else { panic!() };
        assert_eq!(f.params.len(), 2);
        assert_eq!(f.params[1].default_text.as_deref(), Some("10"));
        let StmtKind::If { branches } = &f.body.stmts[0].kind else { panic!() };
        assert_eq!(branches.len(), 3);
    }

    #[test]
    fn precedence() {
        let p = parse_src("x = 1 + 2 * 3 == 7 and not y\n");
        let StmtKind::Assign { value, .. } = &p.module.body[0].kind else { panic!() };
        let ExprKind::Binary(BinOp::And, l, r) = &value.kind else { panic!("{value:?}") };
        assert!(matches!(l.kind, ExprKind::Binary(BinOp::Eq, _, _)));
        assert!(matches!(r.kind, ExprKind::Unary(UnOp::Not, _)));
    }

    #[test]
    fn ternary_binds_loosest_and_nests_right() {
        let p = parse_src("x = a or b ? 1 + 2 : c ? 3 : 4\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        let StmtKind::Assign { value, .. } = &p.module.body[0].kind else { panic!() };
        let ExprKind::Ternary { cond, then, otherwise } = &value.kind else { panic!("{value:?}") };
        assert!(matches!(cond.kind, ExprKind::Binary(BinOp::Or, _, _)));
        assert!(matches!(then.kind, ExprKind::Binary(BinOp::Add, _, _)));
        assert!(matches!(otherwise.kind, ExprKind::Ternary { .. }));
    }

    #[test]
    fn ternary_inside_calls_objects_and_conditions() {
        let p = parse_src("log(\"a\" + (x ? \" b\" : \"\"), Color.cyan)\nvar o = {k: x ? 1 : 2}\nif x ? y : z:\n    pass\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert_eq!(p.module.body.len(), 3);
    }

    #[test]
    fn ternary_without_else_is_reported() {
        let errs = errors("x = a ? 1\n");
        assert_eq!(errs.len(), 1, "{errs:#?}");
        assert!(errs[0].contains("Expected `:`"), "{errs:#?}");
    }

    #[test]
    fn objects_with_bare_keys_and_trailing_commas() {
        let p = parse_src("var o = {name: \"x\", \"b\": [1, 2,], line: 3,}\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
    }

    #[test]
    fn syntax_errors_recover_per_line() {
        let errs = errors("var = 3\nvar ok = 1\nif x\n    pass\nfoo(1 2)\nx *= 2\nelse:\n    pass\n");
        assert_eq!(errs.len(), 5, "{errs:#?}");
        assert!(errs[0].starts_with("1:4 Expected a variable name"));
        assert!(errs[1].starts_with("3:4 Expected `:`"));
        assert!(errs[2].starts_with("5:6 Expected `,` or `)`"));
        assert!(errs[3].contains("only has `+=` and `-=`"));
        assert!(errs[4].contains("`else` without a matching `if`"));
    }

    #[test]
    fn trailing_dot_keeps_receiver() {
        let p = parse_src("res.\n");
        let StmtKind::Expr(e) = &p.module.body[0].kind else { panic!() };
        assert!(matches!(&e.kind, ExprKind::Attr { name: None, .. }));
    }

    #[test]
    fn single_line_block_and_semicolons() {
        let p = parse_src("if x: return\na = 1; b = 2\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert_eq!(p.module.body.len(), 3);
    }

    #[test]
    fn in_operator_is_reported() {
        let errs = errors("if 1 in l:\n    pass\n");
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains("no `in` operator"));
    }

    #[test]
    fn try_catch() {
        let p = parse_src("try:\n    a()\ncatch e:\n    log(e.message)\n");
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        assert!(matches!(&p.module.body[0].kind, StmtKind::Try { catch_var: Some(v), .. } if v.name == "e"));
    }
}
