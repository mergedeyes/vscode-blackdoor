//! Semantic tokens: what each word is, for editors that color by the language
//! server instead of (or on top of) a grammar, such as Neovim, Emacs with
//! lsp-mode, Sublime Text's LSP package and Kate.
//!
//! Names are colored by what they resolve to (a parameter, a function of the
//! script, an API function, a method, a field, a `Color` constant), not by
//! how they look. VS Code keeps its TextMate grammar, whose colors match the
//! game's editor, and asks for no semantic tokens (`semanticTokens: false`).

use crate::analysis::{Analysis, DeclKind, Target};
use crate::ast::StmtKind;
use crate::syntax::{Kw, Op, Pos, Span, Tok};
use std::collections::{HashMap, HashSet};
use tower_lsp_server::ls_types::{SemanticToken, SemanticTokenModifier, SemanticTokenType, SemanticTokensLegend};

/// Token types, in legend order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyword,
    Operator,
    Comment,
    String,
    Number,
    Variable,
    Parameter,
    Function,
    Method,
    Property,
    Namespace,
    Enum,
    EnumMember,
}

const TYPES: [SemanticTokenType; 13] = [
    SemanticTokenType::KEYWORD,
    SemanticTokenType::OPERATOR,
    SemanticTokenType::COMMENT,
    SemanticTokenType::STRING,
    SemanticTokenType::NUMBER,
    SemanticTokenType::VARIABLE,
    SemanticTokenType::PARAMETER,
    SemanticTokenType::FUNCTION,
    SemanticTokenType::METHOD,
    SemanticTokenType::PROPERTY,
    SemanticTokenType::NAMESPACE,
    SemanticTokenType::ENUM,
    SemanticTokenType::ENUM_MEMBER,
];

/// Modifier bits, in legend order.
pub const DECLARATION: u32 = 1 << 0;
pub const DEFAULT_LIBRARY: u32 = 1 << 1;
pub const READONLY: u32 = 1 << 2;

const MODIFIERS: [SemanticTokenModifier; 3] =
    [SemanticTokenModifier::DECLARATION, SemanticTokenModifier::DEFAULT_LIBRARY, SemanticTokenModifier::READONLY];

pub fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend { token_types: TYPES.to_vec(), token_modifiers: MODIFIERS.to_vec() }
}

/// One colored range. Every token sits on a single line: strings and
/// comments end with their line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub span: Span,
    pub kind: Kind,
    pub mods: u32,
}

/// The document's tokens in source order.
pub fn tokens(a: &Analysis) -> Vec<Token> {
    let refs: HashMap<Pos, &Target> =
        a.refs.iter().filter(|r| r.span.start.line == r.span.end.line).map(|r| (r.span.start, &r.target)).collect();
    let mut render_keywords = HashSet::new();
    a.module.walk_stmts(&mut |s, _| {
        if matches!(s.kind, StmtKind::Render { .. }) {
            render_keywords.insert(s.keyword.start);
        }
    });

    let toks = &a.tokens;
    let mut out = Vec::with_capacity(toks.len() + a.comments.len());
    for (i, t) in toks.iter().enumerate() {
        let after_dot = i > 0 && toks[i - 1].is_op(Op::Dot);
        let before = |op: Op| toks.get(i + 1).is_some_and(|n| n.is_op(op));
        let (kind, mods) = match &t.tok {
            // `e.line`, `x.in`: keywords are fine as field names.
            Tok::Kw(_) if after_dot => member(before(Op::LParen)),
            Tok::Kw(Kw::True | Kw::False | Kw::None) => (Kind::EnumMember, READONLY | DEFAULT_LIBRARY),
            Tok::Kw(_) => (Kind::Keyword, 0),
            Tok::Number(_) => (Kind::Number, 0),
            Tok::Str(_) => (Kind::String, 0),
            Tok::Op(op) if is_operator(*op) => (Kind::Operator, 0),
            Tok::Name(_) if render_keywords.contains(&t.span.start) => (Kind::Keyword, 0),
            Tok::Name(_) => match refs.get(&t.span.start) {
                Some(target) => resolved(a, target, t.span, before(Op::LParen)),
                None if after_dot => member(before(Op::LParen)),
                // A bare object key: `{name: "x"}`.
                None if before(Op::Colon) && i > 0 && (toks[i - 1].is_op(Op::LBrace) || toks[i - 1].is_op(Op::Comma)) => {
                    (Kind::Property, 0)
                }
                None if before(Op::LParen) => (Kind::Function, 0),
                None => (Kind::Variable, 0),
            },
            _ => continue,
        };
        if t.span.start == t.span.end || t.span.start.line != t.span.end.line {
            continue;
        }
        out.push(Token { span: t.span, kind, mods });
    }
    for c in &a.comments {
        out.push(Token { span: c.span, kind: Kind::Comment, mods: 0 });
    }
    out.sort_by_key(|t| t.span.start);
    out
}

fn member(call: bool) -> (Kind, u32) {
    if call { (Kind::Method, 0) } else { (Kind::Property, 0) }
}

fn resolved(a: &Analysis, target: &Target, span: Span, call: bool) -> (Kind, u32) {
    match target {
        Target::Decl(id) => {
            let d = &a.decls[*id];
            let decl = if d.span == span { DECLARATION } else { 0 };
            let kind = match d.kind {
                DeclKind::Var | DeclKind::LoopVar | DeclKind::CatchVar => Kind::Variable,
                DeclKind::Param => Kind::Parameter,
                DeclKind::Func => Kind::Function,
                DeclKind::Import => Kind::Namespace,
                DeclKind::Imported => match d.import {
                    Some((i, Some(e))) if a.imports[i].exports[e].is_func => Kind::Function,
                    _ if call => Kind::Function,
                    _ => Kind::Variable,
                },
            };
            (kind, decl)
        }
        Target::Api(_) => (Kind::Function, DEFAULT_LIBRARY),
        Target::Method { .. } => (Kind::Method, DEFAULT_LIBRARY),
        Target::Field { .. } => (Kind::Property, 0),
        Target::Color(None) => (Kind::Enum, DEFAULT_LIBRARY),
        Target::Color(Some(_)) => (Kind::EnumMember, READONLY | DEFAULT_LIBRARY),
        Target::Member { import, name } => {
            let is_func = a.imports.get(*import).and_then(|i| i.exports.iter().find(|e| &e.name == name)).map(|e| e.is_func);
            match is_func {
                Some(true) => (Kind::Function, 0),
                Some(false) => (Kind::Property, 0),
                None => member(call),
            }
        }
        Target::Param(_) | Target::Import(_) | Target::Unknown => {
            if call {
                (Kind::Function, 0)
            } else {
                (Kind::Variable, 0)
            }
        }
    }
}

/// Operators get a token; brackets, `,`, `:`, `;` and `.` stay punctuation.
fn is_operator(op: Op) -> bool {
    !matches!(
        op,
        Op::LParen | Op::RParen | Op::LBracket | Op::RBracket | Op::LBrace | Op::RBrace | Op::Comma | Op::Colon | Op::Dot | Op::Semicolon
    )
}

/// The LSP encoding: each token relative to the one before it.
pub fn encode(tokens: &[Token]) -> Vec<SemanticToken> {
    let mut out = Vec::with_capacity(tokens.len());
    let mut prev = Pos::new(0, 0);
    let mut last_end = Pos::new(0, 0);
    for t in tokens {
        // Tokens must not overlap; skip one that starts inside the last.
        if t.span.start < last_end {
            continue;
        }
        let delta_line = t.span.start.line - prev.line;
        let delta_start = if delta_line == 0 { t.span.start.col - prev.col } else { t.span.start.col };
        out.push(SemanticToken {
            delta_line,
            delta_start,
            length: t.span.end.col - t.span.start.col,
            token_type: t.kind as u32,
            token_modifiers_bitset: t.mods,
        });
        prev = t.span.start;
        last_end = t.span.end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{NoImports, analyze};

    /// `text:kind` for every token, with `+decl`, `+lib` and `+ro` for the modifiers.
    fn show(src: &str) -> Vec<String> {
        let a = analyze(src, &NoImports);
        let lines: Vec<&str> = src.split('\n').collect();
        tokens(&a)
            .iter()
            .map(|t| {
                let line: Vec<u16> = lines[t.span.start.line as usize].encode_utf16().collect();
                let text = String::from_utf16_lossy(&line[t.span.start.col as usize..t.span.end.col as usize]);
                let mut s = format!("{text}:{:?}", t.kind);
                for (bit, name) in [(DECLARATION, "decl"), (DEFAULT_LIBRARY, "lib"), (READONLY, "ro")] {
                    if t.mods & bit != 0 {
                        s.push('+');
                        s.push_str(name);
                    }
                }
                s
            })
            .collect()
    }

    #[test]
    fn legend_matches_kinds() {
        assert_eq!(TYPES.len(), Kind::EnumMember as usize + 1);
        assert_eq!(TYPES[Kind::Property as usize], SemanticTokenType::PROPERTY);
    }

    #[test]
    fn names_by_what_they_resolve_to() {
        let src = "func f(conn, n=1):\n    var res = crack(conn)\n    log(res.success, Color.red)\n    return f(conn, n)\n";
        assert_eq!(
            show(src),
            [
                "func:Keyword",
                "f:Function+decl",
                "conn:Parameter+decl",
                "n:Parameter+decl",
                "=:Operator",
                "1:Number",
                "var:Keyword",
                "res:Variable+decl",
                "=:Operator",
                "crack:Function+lib",
                "conn:Parameter",
                "log:Function+lib",
                "res:Variable",
                "success:Property",
                "Color:Enum+lib",
                "red:EnumMember+lib+ro",
                "return:Keyword",
                "f:Function",
                "conn:Parameter",
                "n:Parameter",
            ]
        );
    }

    #[test]
    fn methods_keys_render_comments_and_constants() {
        let src = "var o = {name: \"x\", n: none} # c\nif o.name.ends_with('.log'):\n    pass\nrender:\n    log(true)\nvar render = 1\n";
        let s = show(src);
        assert!(s.contains(&"name:Property".to_string()), "{s:?}");
        assert!(s.contains(&"none:EnumMember+lib+ro".to_string()), "{s:?}");
        assert!(s.contains(&"# c:Comment".to_string()), "{s:?}");
        assert!(s.contains(&"ends_with:Method+lib".to_string()), "{s:?}");
        assert!(s.contains(&"'.log':String".to_string()), "{s:?}");
        assert!(s.contains(&"render:Keyword".to_string()), "{s:?}");
        assert!(s.contains(&"render:Variable+decl".to_string()), "{s:?}");
        assert!(s.contains(&"true:EnumMember+lib+ro".to_string()), "{s:?}");
    }

    #[test]
    fn imports_and_unknown_names() {
        let s = show("import \"utils\" as u\nu.helper(1)\nmissing(2)\nother\n");
        assert_eq!(s[..3], ["import:Keyword", "\"utils\":String", "as:Keyword"]);
        assert!(s.contains(&"u:Namespace+decl".to_string()), "{s:?}");
        assert!(s.contains(&"helper:Method".to_string()), "{s:?}");
        assert!(s.contains(&"missing:Function".to_string()), "{s:?}");
        assert!(s.contains(&"other:Variable".to_string()), "{s:?}");
    }

    #[test]
    fn encoding_is_relative() {
        let a = analyze("var x = 1\n  # c\nlog(x)\n", &NoImports);
        let data: Vec<[u32; 5]> =
            encode(&tokens(&a)).iter().map(|t| [t.delta_line, t.delta_start, t.length, t.token_type, t.token_modifiers_bitset]).collect();
        assert_eq!(
            data,
            [
                [0, 0, 3, Kind::Keyword as u32, 0],
                [0, 4, 1, Kind::Variable as u32, DECLARATION],
                [0, 2, 1, Kind::Operator as u32, 0],
                [0, 2, 1, Kind::Number as u32, 0],
                [1, 2, 3, Kind::Comment as u32, 0],
                [1, 0, 3, Kind::Function as u32, DEFAULT_LIBRARY],
                [0, 4, 1, Kind::Variable as u32, 0],
            ]
        );
    }

    #[test]
    fn sample_has_no_overlaps() {
        let a = analyze(include_str!("../../examples/sample.bd"), &NoImports);
        let toks = tokens(&a);
        assert!(toks.len() > 200, "{}", toks.len());
        assert_eq!(encode(&toks).len(), toks.len());
    }
}
