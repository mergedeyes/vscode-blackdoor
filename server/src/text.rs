//! Line and column helpers (LSP columns are UTF-16 code units), and a
//! lexical scan of the current line for signature help and string
//! completions, which have to work on half-typed code.

/// The text of line `n` without its line break.
pub fn line(text: &str, n: u32) -> &str {
    let l = text.split('\n').nth(n as usize).unwrap_or("");
    l.strip_suffix('\r').unwrap_or(l)
}

/// Byte offset in `line` of UTF-16 column `col` (clamped to the line).
pub fn byte_of_col(line: &str, col: u32) -> usize {
    let mut units = 0u32;
    for (i, c) in line.char_indices() {
        if units >= col {
            return i;
        }
        units += c.len_utf16() as u32;
    }
    line.len()
}

/// UTF-16 column of byte offset `byte` in `line`.
pub fn col_of_byte(line: &str, byte: usize) -> u32 {
    line[..byte.min(line.len())].encode_utf16().count() as u32
}

/// The slice between two UTF-16 columns of a line.
pub fn slice_cols(line: &str, start: u32, end: u32) -> &str {
    let a = byte_of_col(line, start);
    let b = byte_of_col(line, end).max(a);
    &line[a..b]
}

#[derive(Debug, PartialEq, Eq)]
pub struct CallSite {
    pub name: String,
    pub is_method: bool,
    /// Zero-based index of the argument the cursor is in.
    pub arg: usize,
    /// Byte offset of the name in the prefix (a method's `.` is right before it).
    pub name_at: usize,
}

/// Words that can precede "(" without being a call.
const NOT_CALLS: &[&str] = &["if", "elif", "while", "for", "in", "return", "not", "and", "or", "func"];

/// The innermost unclosed call in `prefix` (the line up to the cursor), e.g.
/// `connect(target, ` -> connect, argument 1. Commas inside nested brackets
/// and strings don't count. None in a comment, outside any call, or inside a
/// `func name(...)` definition.
pub fn enclosing_call(prefix: &str) -> Option<CallSite> {
    struct Frame {
        open: char,
        name: Option<(String, usize, bool)>,
        commas: usize,
    }
    let mut stack: Vec<Frame> = Vec::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in prefix.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '#' => return None,
            '(' | '[' | '{' => {
                let mut frame = Frame { open: c, name: None, commas: 0 };
                if c == '(' {
                    let head = &prefix[..i];
                    let trimmed = head.trim_end();
                    let word_start = trimmed.rfind(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')).map(|p| p + 1).unwrap_or(0);
                    let word = &trimmed[word_start..];
                    let before = trimmed[..word_start].trim_end();
                    let is_def = before.ends_with("func")
                        && before[..before.len() - 4].chars().last().is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_');
                    let starts_ok = word.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_');
                    if starts_ok && !NOT_CALLS.contains(&word) && !is_def {
                        frame.name = Some((word.to_string(), word_start, before.ends_with('.')));
                    }
                }
                stack.push(frame);
            }
            ')' | ']' | '}' => {
                stack.pop();
            }
            ',' => {
                if let Some(f) = stack.last_mut() {
                    f.commas += 1;
                }
            }
            _ => {}
        }
    }
    // Inside a list/object literal that is itself an argument, help with the call around it.
    stack.iter().rev().find_map(|f| match (&f.name, f.open) {
        (Some((name, at, method)), '(') => Some(CallSite { name: name.clone(), is_method: *method, arg: f.commas, name_at: *at }),
        _ => None,
    })
}

/// When the end of `prefix` is inside a string literal: the byte offset just
/// after its opening quote. None in code or in a comment.
pub fn open_string(prefix: &str) -> Option<usize> {
    let mut quote: Option<(char, usize)> = None;
    let mut escaped = false;
    for (i, c) in prefix.char_indices() {
        if let Some((q, _)) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some((c, i + 1)),
            '#' => return None,
            _ => {}
        }
    }
    quote.map(|(_, at)| at)
}

/// True when the end of `prefix` is inside a `#` comment.
pub fn in_comment(prefix: &str) -> bool {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in prefix.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '#' => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(p: &str) -> Option<(String, bool, usize)> {
        enclosing_call(p).map(|c| (c.name, c.is_method, c.arg))
    }

    #[test]
    fn finds_the_enclosing_call() {
        assert_eq!(call("connect("), Some(("connect".into(), false, 0)));
        assert_eq!(call("var c = connect(\"root@1.2.3.4\", "), Some(("connect".into(), false, 1)));
        assert_eq!(call("log(str(len([1, 2, 3])), \"a, b\", "), Some(("log".into(), false, 2)));
        assert_eq!(call("s.substr(0, "), Some(("substr".into(), true, 1)));
        assert_eq!(call("ui_form(\"T\", [{name: \"a\", label: \"b\"}, "), Some(("ui_form".into(), false, 1)));
        assert_eq!(call("encode(\"he"), Some(("encode".into(), false, 0)));
    }

    #[test]
    fn nothing_to_help_with() {
        assert_eq!(call("crack(conn)"), None);
        assert_eq!(call("# connect("), None);
        assert_eq!(call("if ("), None);
        assert_eq!(call("func greet(name, "), None);
        assert_eq!(call("var l = [1, "), None);
    }

    #[test]
    fn strings_and_comments() {
        assert_eq!(open_string("encode(\"he"), Some(8));
        assert_eq!(open_string("encode(\"hex\", "), None);
        assert_eq!(open_string("x = 'it\\'s"), Some(5));
        assert!(in_comment("x = 1 # note"));
        assert!(!in_comment("x = \"# not\""));
    }

    #[test]
    fn utf16_columns() {
        let l = "a😀b";
        assert_eq!(byte_of_col(l, 3), 5);
        assert_eq!(col_of_byte(l, 5), 3);
        assert_eq!(slice_cols(l, 1, 3), "😀");
    }
}
