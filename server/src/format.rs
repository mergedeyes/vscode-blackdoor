//! A conservative formatter: re-indents blocks, normalizes spaces between
//! tokens, trims trailing whitespace and collapses runs of blank lines.
//!
//! Every line is rebuilt from the lexer's tokens using their original source
//! text, so the formatter can't change what the code means. It refuses to run
//! on a file with syntax errors, and lines inside a multi-line bracket keep
//! their own layout (only shifted along with the line that opened it).

use crate::analysis::Analysis;
use crate::syntax::{Kw, Op, Tok, Token};
use crate::text;

pub struct Options {
    pub tab_size: u32,
    pub insert_spaces: bool,
}

/// The formatted text, or None when the file has syntax errors.
pub fn format(src: &str, a: &Analysis, opts: &Options) -> Option<String> {
    if a.has_syntax_errors {
        return None;
    }
    let unit = if opts.insert_spaces { " ".repeat(opts.tab_size.max(1) as usize) } else { "\t".to_string() };
    let lines: Vec<&str> = src.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();

    // Tokens per physical line, and the block depth of each line that starts a statement.
    let mut by_line: Vec<Vec<&Token>> = vec![Vec::new(); lines.len()];
    let mut depth_of: Vec<Option<usize>> = vec![None; lines.len()];
    let mut depth: usize = 0;
    let mut line_start = true;
    for t in &a.tokens {
        match t.tok {
            Tok::Indent => depth += 1,
            Tok::Dedent => depth = depth.saturating_sub(1),
            Tok::Newline => line_start = true,
            Tok::Eof => {}
            _ => {
                let l = t.span.start.line as usize;
                if line_start {
                    depth_of[l] = Some(depth);
                    line_start = false;
                }
                if l < by_line.len() {
                    by_line[l].push(t);
                }
            }
        }
    }

    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut shift: i64 = 0; // indentation change of the statement a continuation line belongs to
    let mut blank_run = 0;
    for (i, raw) in lines.iter().enumerate() {
        let info = a.lines.get(i).cloned().unwrap_or_default();
        let trimmed = raw.trim_end();
        if info.continuation {
            out.push(shift_line(trimmed, shift));
            blank_run = 0;
            continue;
        }
        if trimmed.trim().is_empty() {
            blank_run += 1;
            if blank_run <= 2 {
                out.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        let old_indent = indent_width(trimmed, opts.tab_size);
        if let Some(d) = depth_of[i] {
            let new_indent = unit.repeat(d);
            shift = indent_width(&new_indent, opts.tab_size) as i64 - old_indent as i64;
            out.push(format!("{new_indent}{}", rebuild_line(trimmed, &by_line[i], a, i as u32)));
        } else {
            // A comment-only line: align it with the code line below it when
            // it was aligned with that line before, else keep it as it is.
            let next = (i + 1..lines.len()).find(|&j| depth_of[j].is_some());
            let body = trimmed.trim_start();
            let new = match next {
                Some(j) if indent_width(lines[j], opts.tab_size) == old_indent => format!("{}{body}", unit.repeat(depth_of[j].unwrap())),
                _ => trimmed.to_string(),
            };
            out.push(new);
        }
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let mut s = out.join("\n");
    s.push('\n');
    Some(s)
}

fn indent_width(line: &str, tab: u32) -> u32 {
    let mut w = 0;
    for c in line.chars() {
        match c {
            ' ' => w += 1,
            '\t' => w = (w / tab.max(1) + 1) * tab.max(1),
            _ => break,
        }
    }
    w
}

/// Moves a continuation line by `shift` columns. Its leading whitespace is
/// alignment, so it is rewritten as spaces whatever the indent unit is.
fn shift_line(line: &str, shift: i64) -> String {
    if shift == 0 || line.trim().is_empty() {
        return line.to_string();
    }
    let body = line.trim_start();
    let width = line.len() - body.len();
    let new = (width as i64 + shift).max(0) as usize;
    format!("{}{body}", " ".repeat(new))
}

/// Original source text of a token.
fn tok_text<'a>(line: &'a str, t: &Token) -> &'a str {
    text::slice_cols(line, t.span.start.col, t.span.end.col)
}

fn rebuild_line(line: &str, toks: &[&Token], a: &Analysis, lineno: u32) -> String {
    let mut s = String::new();
    let mut prev: Option<&Token> = None;
    let mut depth = 0i32; // bracket depth within this line
    // Bracket depths of the `?`s still waiting for their `:`. The `:` that
    // answers one is spaced like an operator, unlike a block or object `:`.
    let mut questions: Vec<i32> = Vec::new();
    let in_func_header = toks.first().is_some_and(|t| t.is_kw(Kw::Func));
    for (i, t) in toks.iter().enumerate() {
        let ternary_colon = t.is_op(Op::Colon) && questions.last() == Some(&depth);
        if ternary_colon {
            questions.pop();
        }
        if let Some(p) = prev {
            if ternary_colon || space_between(p, t, toks.get(i.wrapping_sub(2)).copied(), in_func_header && depth > 0) {
                s.push(' ');
            }
        }
        s.push_str(tok_text(line, t));
        match t.tok {
            Tok::Op(Op::LParen | Op::LBracket | Op::LBrace) => depth += 1,
            Tok::Op(Op::RParen | Op::RBracket | Op::RBrace) => depth -= 1,
            Tok::Op(Op::Question) => questions.push(depth),
            _ => {}
        }
        prev = Some(t);
    }
    // A trailing comment on the same line.
    if let Some(c) = a.comments.iter().find(|c| c.span.start.line == lineno && !c.own_line) {
        let last_end = toks.last().map(|t| t.span.end.col).unwrap_or(0);
        let gap = c.span.start.col.saturating_sub(last_end);
        s.push_str(if gap >= 2 { "  " } else { " " });
        s.push_str(text::slice_cols(line, c.span.start.col, c.span.end.col).trim_end());
    }
    s
}

/// True when `t` (after `p`) is an operand-ending token, so a following
/// `-` is binary.
fn ends_operand(t: &Token) -> bool {
    matches!(
        t.tok,
        Tok::Name(_)
            | Tok::Number(_)
            | Tok::Str(_)
            | Tok::Kw(Kw::True | Kw::False | Kw::None)
            | Tok::Op(Op::RParen | Op::RBracket | Op::RBrace)
    )
}

fn is_binary_op(op: Op) -> bool {
    matches!(
        op,
        Op::Plus
            | Op::Minus
            | Op::Star
            | Op::Slash
            | Op::Percent
            | Op::Amp
            | Op::Pipe
            | Op::Caret
            | Op::Shl
            | Op::Shr
            | Op::Assign
            | Op::EqEq
            | Op::NotEq
            | Op::Lt
            | Op::Le
            | Op::Gt
            | Op::Ge
            | Op::PlusEq
            | Op::MinusEq
            | Op::StarEq
            | Op::SlashEq
            | Op::PercentEq
            | Op::Question
    )
}

/// Whether `op` token `t` is a unary minus / invert (decided by what precedes it).
fn is_unary(t: &Token, prev: Option<&Token>) -> bool {
    match t.tok {
        Tok::Op(Op::Tilde) => true,
        Tok::Op(Op::Minus) => prev.is_none_or(|p| !ends_operand(p)),
        _ => false,
    }
}

fn space_between(p: &Token, t: &Token, before_p: Option<&Token>, func_params: bool) -> bool {
    use Op::*;
    // Defaults in `func f(a, b=1)` are written without spaces.
    if func_params && (p.is_op(Assign) || t.is_op(Assign)) {
        return false;
    }
    match (&p.tok, &t.tok) {
        // Never a space before these.
        (_, Tok::Op(RParen | RBracket | RBrace | Comma | Colon | Semicolon | Dot)) => false,
        // Never after these.
        (Tok::Op(LParen | LBracket | LBrace | Dot), _) => false,
        // Calls and indexing hug their callee.
        (Tok::Name(_) | Tok::Op(RParen | RBracket) | Tok::Str(_), Tok::Op(LParen | LBracket)) => false,
        (Tok::Op(Comma | Colon | Semicolon), _) => true,
        // Unary minus / invert: no space after.
        (Tok::Op(Minus | Tilde), _) if is_unary(p, before_p) => false,
        (_, Tok::Op(op)) if is_binary_op(*op) => true,
        (Tok::Op(op), _) if is_binary_op(*op) => true,
        (Tok::Kw(_), _) | (_, Tok::Kw(_)) => true,
        (Tok::Op(Tilde), _) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{NoImports, analyze};
    use crate::syntax::lex;

    fn fmt(src: &str) -> String {
        let a = analyze(src, &NoImports);
        format(src, &a, &Options { tab_size: 4, insert_spaces: true }).expect("formats")
    }

    fn token_texts(src: &str) -> Vec<String> {
        let lines: Vec<&str> = src.split('\n').collect();
        lex(src)
            .tokens
            .iter()
            .filter(|t| !matches!(t.tok, Tok::Newline | Tok::Indent | Tok::Dedent | Tok::Eof))
            .map(|t| tok_text(lines[t.span.start.line as usize], t).to_string())
            .collect()
    }

    #[test]
    fn spacing_and_indentation() {
        let src = "var x=1+2*-3\nif x>2 :\n  log( str(x) ,\"a\" )# hi\n  l[0]=foo (1)\nfunc f(a, b = 1):\n\treturn not a and-b\nx+=  1\nvar o = {\"a\" :1, name:[1,2]}\n";
        let want = "var x = 1 + 2 * -3\nif x > 2:\n    log(str(x), \"a\") # hi\n    l[0] = foo(1)\nfunc f(a, b=1):\n    return not a and -b\nx += 1\nvar o = {\"a\": 1, name: [1, 2]}\n";
        assert_eq!(fmt(src), want);
    }

    #[test]
    fn ternary_colon_is_spaced_like_an_operator() {
        let src = "var a=x?1:-2\nvar o = {k:x?{j:1}:2}\nif x?y:z:\n  log(\"a\"+(x?\"b\":\"c\"))\n";
        let want = "var a = x ? 1 : -2\nvar o = {k: x ? {j: 1} : 2}\nif x ? y : z:\n    log(\"a\" + (x ? \"b\" : \"c\"))\n";
        assert_eq!(fmt(src), want);
    }

    #[test]
    fn keeps_strings_numbers_and_continuations() {
        let src = "if true:\n  var l = [1,\n           2.50]\n  log('a  b')\n";
        assert_eq!(fmt(src), "if true:\n    var l = [1,\n             2.50]\n    log('a  b')\n");
    }

    #[test]
    fn blank_lines_and_comments() {
        let src = "# header\n\n\n\n\nvar a = 1   \nif a:\n  # inside\n  pass\n\n\n";
        assert_eq!(fmt(src), "# header\n\n\nvar a = 1\nif a:\n    # inside\n    pass\n");
    }

    #[test]
    fn refuses_files_with_syntax_errors() {
        let src = "var = 1\n";
        let a = analyze(src, &NoImports);
        assert!(format(src, &a, &Options { tab_size: 4, insert_spaces: true }).is_none());
    }

    #[test]
    fn sample_is_stable_and_token_preserving() {
        let src = include_str!("../../examples/sample.bd");
        // The sample ends with a deliberately broken string; format the rest.
        let src = &src[..src.find("var broken").unwrap()];
        let once = fmt(src);
        assert_eq!(token_texts(&once), token_texts(src));
        assert_eq!(fmt(&once), once, "formatting is idempotent");
    }
}
