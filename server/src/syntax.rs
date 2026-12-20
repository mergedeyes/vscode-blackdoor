//! Tokens, spans and the lexer for BDScript.
//!
//! BDScript is line-oriented with Python-style indentation. The lexer turns
//! leading whitespace into `Indent` / `Dedent` tokens and ends every logical
//! line with `Newline`. Newlines inside brackets continue the line, except
//! when the next line clearly starts a new statement at the bracket's own
//! indentation or less; then the bracket is reported as unclosed, so one
//! half-typed call does not swallow the rest of the file.

/// A position in LSP terms: zero-based line, column in UTF-16 code units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

impl Pos {
    pub fn new(line: u32, col: u32) -> Self {
        Pos { line, col }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: Pos,
    pub end: Pos,
}

impl Span {
    pub fn new(start: Pos, end: Pos) -> Self {
        Span { start, end }
    }
    pub fn at(p: Pos) -> Self {
        Span { start: p, end: p }
    }
    /// The smallest span covering both.
    pub fn to(self, other: Span) -> Span {
        Span { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
    /// True when `p` is inside the span or touches either end.
    pub fn contains(&self, p: Pos) -> bool {
        self.start <= p && p <= self.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Hint,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Tag {
    #[default]
    None,
    /// Shown faded (unreachable or unused code).
    Unnecessary,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub span: Span,
    pub severity: Severity,
    pub message: String,
    /// Stable short code, e.g. "render-cost", shown next to the message.
    pub code: &'static str,
    pub tag: Tag,
}

impl Diag {
    pub fn new(span: Span, severity: Severity, code: &'static str, message: impl Into<String>) -> Self {
        Diag { span, severity, message: message.into(), code, tag: Tag::None }
    }
    pub fn error(span: Span, code: &'static str, message: impl Into<String>) -> Self {
        Self::new(span, Severity::Error, code, message)
    }
    pub fn warning(span: Span, code: &'static str, message: impl Into<String>) -> Self {
        Self::new(span, Severity::Warning, code, message)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kw {
    Var,
    Func,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Return,
    Break,
    Continue,
    Pass,
    Try,
    Catch,
    Import,
    As,
    And,
    Or,
    Not,
    True,
    False,
    None,
}

impl Kw {
    pub fn from_str(s: &str) -> Option<Kw> {
        Some(match s {
            "var" => Kw::Var,
            "func" => Kw::Func,
            "if" => Kw::If,
            "elif" => Kw::Elif,
            "else" => Kw::Else,
            "while" => Kw::While,
            "for" => Kw::For,
            "in" => Kw::In,
            "return" => Kw::Return,
            "break" => Kw::Break,
            "continue" => Kw::Continue,
            "pass" => Kw::Pass,
            "try" => Kw::Try,
            "catch" => Kw::Catch,
            "import" => Kw::Import,
            "as" => Kw::As,
            "and" => Kw::And,
            "or" => Kw::Or,
            "not" => Kw::Not,
            "true" => Kw::True,
            "false" => Kw::False,
            "none" => Kw::None,
            _ => return None,
        })
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Kw::Var => "var",
            Kw::Func => "func",
            Kw::If => "if",
            Kw::Elif => "elif",
            Kw::Else => "else",
            Kw::While => "while",
            Kw::For => "for",
            Kw::In => "in",
            Kw::Return => "return",
            Kw::Break => "break",
            Kw::Continue => "continue",
            Kw::Pass => "pass",
            Kw::Try => "try",
            Kw::Catch => "catch",
            Kw::Import => "import",
            Kw::As => "as",
            Kw::And => "and",
            Kw::Or => "or",
            Kw::Not => "not",
            Kw::True => "true",
            Kw::False => "false",
            Kw::None => "none",
        }
    }
    /// Keywords that can only start a statement.
    pub fn starts_statement(self) -> bool {
        matches!(
            self,
            Kw::Var
                | Kw::Func
                | Kw::If
                | Kw::Elif
                | Kw::Else
                | Kw::While
                | Kw::For
                | Kw::Return
                | Kw::Break
                | Kw::Continue
                | Kw::Pass
                | Kw::Try
                | Kw::Catch
                | Kw::Import
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Amp,
    Pipe,
    Caret,
    Tilde,
    Shl,
    Shr,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Semicolon,
    Question,
}

impl Op {
    pub fn as_str(self) -> &'static str {
        match self {
            Op::Plus => "+",
            Op::Minus => "-",
            Op::Star => "*",
            Op::Slash => "/",
            Op::Percent => "%",
            Op::Amp => "&",
            Op::Pipe => "|",
            Op::Caret => "^",
            Op::Tilde => "~",
            Op::Shl => "<<",
            Op::Shr => ">>",
            Op::Assign => "=",
            Op::EqEq => "==",
            Op::NotEq => "!=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::PlusEq => "+=",
            Op::MinusEq => "-=",
            Op::StarEq => "*=",
            Op::SlashEq => "/=",
            Op::PercentEq => "%=",
            Op::LParen => "(",
            Op::RParen => ")",
            Op::LBracket => "[",
            Op::RBracket => "]",
            Op::LBrace => "{",
            Op::RBrace => "}",
            Op::Comma => ",",
            Op::Colon => ":",
            Op::Dot => ".",
            Op::Semicolon => ";",
            Op::Question => "?",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tok {
    Name(String),
    Number(f64),
    /// The decoded value; the span covers the quotes.
    Str(String),
    Kw(Kw),
    Op(Op),
    Newline,
    Indent,
    Dedent,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

impl Token {
    pub fn is_op(&self, op: Op) -> bool {
        self.tok == Tok::Op(op)
    }
    pub fn is_kw(&self, kw: Kw) -> bool {
        self.tok == Tok::Kw(kw)
    }
    pub fn describe(&self) -> String {
        match &self.tok {
            Tok::Name(n) => format!("`{n}`"),
            Tok::Number(_) => "a number".into(),
            Tok::Str(_) => "a string".into(),
            Tok::Kw(k) => format!("`{}`", k.as_str()),
            Tok::Op(o) => format!("`{}`", o.as_str()),
            Tok::Newline => "the end of the line".into(),
            Tok::Indent => "an indented block".into(),
            Tok::Dedent | Tok::Eof => "the end of the block".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Comment {
    /// Text after the `#`.
    pub text: String,
    pub span: Span,
    /// True when nothing but whitespace precedes it on its line.
    pub own_line: bool,
}

/// Per physical line facts the formatter and the `# @param` scan need.
#[derive(Clone, Debug, Default)]
pub struct LineInfo {
    /// Holds at least one token (not blank, not only a comment).
    pub has_code: bool,
    /// Starts inside an open bracket from an earlier line.
    pub continuation: bool,
}

pub struct Lexed {
    pub tokens: Vec<Token>,
    pub comments: Vec<Comment>,
    pub lines: Vec<LineInfo>,
    pub diags: Vec<Diag>,
}

const TAB_WIDTH: u32 = 4;

/// UTF-16 width of a char.
fn w16(c: char) -> u32 {
    c.len_utf16() as u32
}

pub fn lex(src: &str) -> Lexed {
    let mut out = Lexed { tokens: Vec::new(), comments: Vec::new(), lines: Vec::new(), diags: Vec::new() };
    let mut indents: Vec<u32> = vec![0];
    // Open brackets: (token, indentation width of the line it opened on).
    let mut brackets: Vec<(Token, u32)> = Vec::new();
    let mut last_line: u32 = 0;
    let mut last_col: u32 = 0;

    for (lineno, raw) in src.split('\n').enumerate() {
        let lineno = lineno as u32;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let chars: Vec<char> = line.chars().collect();
        last_line = lineno;
        last_col = chars.iter().map(|&c| w16(c)).sum();

        // Leading whitespace.
        let mut i = 0;
        let mut col: u32 = 0;
        let mut width: u32 = 0;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            width = if chars[i] == '\t' { (width / TAB_WIDTH + 1) * TAB_WIDTH } else { width + 1 };
            col += 1;
            i += 1;
        }
        let blank = i >= chars.len() || chars[i] == '#';
        let mut info = LineInfo { has_code: false, continuation: !brackets.is_empty() };

        // A statement keyword at or left of an open bracket's line indentation
        // means the bracket was never closed.
        if !blank && !brackets.is_empty() {
            let word: String = chars[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').collect();
            let outer = brackets[0].1;
            if width <= outer && Kw::from_str(&word).is_some_and(|k| k.starts_statement()) {
                for (b, _) in brackets.drain(..) {
                    out.diags.push(Diag::error(b.span, "syntax", format!("`{}` is never closed", op_text(&b))));
                }
                info.continuation = false;
                push_newline(&mut out.tokens, Pos::new(lineno, 0));
            }
        }

        if !blank && brackets.is_empty() {
            let here = Pos::new(lineno, col);
            let top = *indents.last().unwrap();
            if width > top {
                indents.push(width);
                out.tokens.push(Token { tok: Tok::Indent, span: Span::at(here) });
            } else if width < top {
                while width < *indents.last().unwrap() {
                    indents.pop();
                    out.tokens.push(Token { tok: Tok::Dedent, span: Span::at(here) });
                }
                if width != *indents.last().unwrap() {
                    out.diags.push(Diag::error(
                        Span::new(Pos::new(lineno, 0), here),
                        "syntax",
                        "This indentation doesn't match any outer block",
                    ));
                    indents.push(width);
                }
            }
        }

        // The rest of the line.
        while i < chars.len() {
            let c = chars[i];
            let start = Pos::new(lineno, col);
            if c == ' ' || c == '\t' || c == '\r' {
                col += 1;
                i += 1;
                continue;
            }
            if c == '#' {
                let text: String = chars[i + 1..].iter().collect();
                let end_col = col + chars[i..].iter().map(|&c| w16(c)).sum::<u32>();
                out.comments.push(Comment {
                    text,
                    span: Span::new(start, Pos::new(lineno, end_col)),
                    own_line: !info.has_code && !info.continuation,
                });
                break;
            }
            info.has_code = true;
            if c.is_ascii_alphabetic() || c == '_' {
                let mut s = String::new();
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    s.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                let tok = match Kw::from_str(&s) {
                    Some(k) => Tok::Kw(k),
                    None => Tok::Name(s),
                };
                out.tokens.push(Token { tok, span: Span::new(start, Pos::new(lineno, col)) });
                continue;
            }
            if c.is_ascii_digit() {
                let mut s = String::new();
                while i < chars.len() && chars[i].is_ascii_digit() {
                    s.push(chars[i]);
                    i += 1;
                    col += 1;
                }
                if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                    s.push('.');
                    i += 1;
                    col += 1;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        s.push(chars[i]);
                        i += 1;
                        col += 1;
                    }
                }
                let n = s.parse::<f64>().unwrap_or(0.0);
                out.tokens.push(Token { tok: Tok::Number(n), span: Span::new(start, Pos::new(lineno, col)) });
                continue;
            }
            if c == '"' || c == '\'' {
                let quote = c;
                let mut value = String::new();
                i += 1;
                col += 1;
                let mut closed = false;
                while i < chars.len() {
                    let d = chars[i];
                    if d == '\\' && i + 1 < chars.len() {
                        let e = chars[i + 1];
                        value.push(match e {
                            'n' => '\n',
                            't' => '\t',
                            'r' => '\r',
                            '0' => '\0',
                            other => other,
                        });
                        col += 1 + w16(e);
                        i += 2;
                        continue;
                    }
                    col += w16(d);
                    i += 1;
                    if d == quote {
                        closed = true;
                        break;
                    }
                    value.push(d);
                }
                let span = Span::new(start, Pos::new(lineno, col));
                if !closed {
                    out.diags.push(Diag::error(span, "syntax", "This string is never closed (strings end on the same line)"));
                }
                out.tokens.push(Token { tok: Tok::Str(value), span });
                continue;
            }
            let next = chars.get(i + 1).copied();
            let (op, len) = match (c, next) {
                ('<', Some('<')) => (Some(Op::Shl), 2),
                ('>', Some('>')) => (Some(Op::Shr), 2),
                ('=', Some('=')) => (Some(Op::EqEq), 2),
                ('!', Some('=')) => (Some(Op::NotEq), 2),
                ('<', Some('=')) => (Some(Op::Le), 2),
                ('>', Some('=')) => (Some(Op::Ge), 2),
                ('+', Some('=')) => (Some(Op::PlusEq), 2),
                ('-', Some('=')) => (Some(Op::MinusEq), 2),
                ('*', Some('=')) => (Some(Op::StarEq), 2),
                ('/', Some('=')) => (Some(Op::SlashEq), 2),
                ('%', Some('=')) => (Some(Op::PercentEq), 2),
                ('+', _) => (Some(Op::Plus), 1),
                ('-', _) => (Some(Op::Minus), 1),
                ('*', _) => (Some(Op::Star), 1),
                ('/', _) => (Some(Op::Slash), 1),
                ('%', _) => (Some(Op::Percent), 1),
                ('&', _) => (Some(Op::Amp), 1),
                ('|', _) => (Some(Op::Pipe), 1),
                ('^', _) => (Some(Op::Caret), 1),
                ('~', _) => (Some(Op::Tilde), 1),
                ('=', _) => (Some(Op::Assign), 1),
                ('<', _) => (Some(Op::Lt), 1),
                ('>', _) => (Some(Op::Gt), 1),
                ('(', _) => (Some(Op::LParen), 1),
                (')', _) => (Some(Op::RParen), 1),
                ('[', _) => (Some(Op::LBracket), 1),
                (']', _) => (Some(Op::RBracket), 1),
                ('{', _) => (Some(Op::LBrace), 1),
                ('}', _) => (Some(Op::RBrace), 1),
                (',', _) => (Some(Op::Comma), 1),
                (':', _) => (Some(Op::Colon), 1),
                ('.', _) => (Some(Op::Dot), 1),
                (';', _) => (Some(Op::Semicolon), 1),
                ('?', _) => (Some(Op::Question), 1),
                _ => (None, 1),
            };
            let span = Span::new(start, Pos::new(lineno, col + len as u32));
            match op {
                Some(op) => {
                    let token = Token { tok: Tok::Op(op), span };
                    match op {
                        Op::LParen | Op::LBracket | Op::LBrace => brackets.push((token.clone(), width)),
                        Op::RParen | Op::RBracket | Op::RBrace => {
                            let want = match op {
                                Op::RParen => Op::LParen,
                                Op::RBracket => Op::LBracket,
                                _ => Op::LBrace,
                            };
                            match brackets.last() {
                                Some((open, _)) if open.is_op(want) => {
                                    brackets.pop();
                                }
                                Some((open, _)) => {
                                    out.diags.push(Diag::error(
                                        span,
                                        "syntax",
                                        format!("`{}` doesn't match the `{}` it closes", op.as_str(), op_text(open)),
                                    ));
                                    brackets.pop();
                                }
                                None => out.diags.push(Diag::error(
                                    span,
                                    "syntax",
                                    format!("`{}` has no matching opening bracket", op.as_str()),
                                )),
                            }
                        }
                        _ => {}
                    }
                    out.tokens.push(token);
                }
                None => {
                    let msg = match c {
                        '!' => "Use `not` for logical negation (`!` only appears in `!=`)".to_string(),
                        _ => format!("Unexpected character `{c}`"),
                    };
                    out.diags.push(Diag::error(Span::new(start, Pos::new(lineno, col + w16(c))), "syntax", msg));
                }
            }
            i += len;
            col += chars[i - len..i].iter().map(|&c| w16(c)).sum::<u32>();
        }

        if info.has_code && brackets.is_empty() {
            push_newline(&mut out.tokens, Pos::new(lineno, col));
        }
        out.lines.push(info);
    }

    let end = Pos::new(last_line, last_col);
    for (b, _) in brackets.drain(..) {
        out.diags.push(Diag::error(b.span, "syntax", format!("`{}` is never closed", op_text(&b))));
    }
    push_newline(&mut out.tokens, end);
    while indents.len() > 1 {
        indents.pop();
        out.tokens.push(Token { tok: Tok::Dedent, span: Span::at(end) });
    }
    out.tokens.push(Token { tok: Tok::Eof, span: Span::at(end) });
    out
}

/// Ends the logical line, unless it is already ended (or nothing is open).
fn push_newline(tokens: &mut Vec<Token>, at: Pos) {
    match tokens.last() {
        None => {}
        Some(t) if matches!(t.tok, Tok::Newline | Tok::Indent | Tok::Dedent) => {}
        Some(_) => tokens.push(Token { tok: Tok::Newline, span: Span::at(at) }),
    }
}

fn op_text(t: &Token) -> &'static str {
    match t.tok {
        Tok::Op(o) => o.as_str(),
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<String> {
        lex(src)
            .tokens
            .iter()
            .map(|t| match &t.tok {
                Tok::Name(n) => n.clone(),
                Tok::Number(n) => n.to_string(),
                Tok::Str(s) => format!("{s:?}"),
                Tok::Kw(k) => k.as_str().to_string(),
                Tok::Op(o) => o.as_str().to_string(),
                Tok::Newline => "NL".into(),
                Tok::Indent => "IN".into(),
                Tok::Dedent => "DE".into(),
                Tok::Eof => "EOF".into(),
            })
            .collect()
    }

    #[test]
    fn indentation_blocks() {
        let k = kinds("if x:\n    y = 1\n\n    # c\n    z\nw\n");
        assert_eq!(k.join(" "), "if x : NL IN y = 1 NL z NL DE w NL EOF");
    }

    #[test]
    fn dedent_at_eof() {
        assert_eq!(kinds("func f():\n    pass").join(" "), "func f ( ) : NL IN pass NL DE EOF");
    }

    #[test]
    fn strings_comments_numbers() {
        let l = lex("log('a # b\\'c') # real\nx = 1.5 + 2");
        assert_eq!(l.comments.len(), 1);
        assert_eq!(l.comments[0].text, " real");
        assert!(!l.comments[0].own_line);
        assert!(matches!(&l.tokens[2].tok, Tok::Str(s) if s == "a # b'c"));
        assert!(l.tokens.iter().any(|t| t.tok == Tok::Number(1.5)));
        assert!(l.diags.is_empty());
    }

    #[test]
    fn brackets_continue_lines() {
        let k = kinds("var l = [1,\n  2]\nx");
        assert_eq!(k.join(" "), "var l = [ 1 , 2 ] NL x NL EOF");
    }

    #[test]
    fn unclosed_bracket_stops_at_next_statement() {
        let l = lex("var a = foo(1,\nvar b = 2\n");
        assert_eq!(l.diags.len(), 1);
        assert!(l.diags[0].message.contains("never closed"));
        let k = kinds("var a = foo(1,\nvar b = 2\n");
        assert_eq!(k.join(" "), "var a = foo ( 1 , NL var b = 2 NL EOF");
    }

    #[test]
    fn unterminated_string_and_bad_chars() {
        let l = lex("var s = \"abc\nvar t = a $ b\nvar u = !a\nvar v = a ? b : c");
        assert_eq!(l.diags.len(), 3, "{:?}", l.diags);
        assert!(l.diags[1].message.contains("Unexpected character `$`"));
        assert!(l.diags[2].message.contains("Use `not`"));
    }

    #[test]
    fn bad_dedent() {
        let l = lex("if x:\n    a\n  b\n");
        assert!(l.diags.iter().any(|d| d.message.contains("indentation")));
    }

    #[test]
    fn utf16_columns() {
        let l = lex("var s = \"😀\" + x");
        let plus = l.tokens.iter().find(|t| t.is_op(Op::Plus)).unwrap();
        // `var s = "` is 9 units, the emoji 2, the quote 1, a space 1.
        assert_eq!(plus.span.start.col, 13);
    }
}
