//! Deduced value types. Deliberately coarse: enough to narrow hovers and
//! completions to the receiver's type and to catch certain mistakes, never
//! clever enough to produce a false error on valid code. Anything not known
//! for sure is `Unknown`, and checks skip it.

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    /// Could be anything.
    Unknown,
    /// Nothing assigned yet (only during inference; shown as unknown).
    Never,
    Number,
    String,
    Bool,
    None,
    List(Box<Ty>),
    Object(Shape),
    Func(FuncRef),
    /// The binding of `import "x" as name`, by import index.
    Module(usize),
    Union(Vec<Ty>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Unknown,
    /// The object an API function returns (or the items of a list it returns).
    Api(String),
    /// An object literal in this file, with its keys.
    Literal(Vec<(String, Ty)>),
    /// The error bound by `catch e:`.
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FuncRef {
    /// Index into the analysis' functions.
    User(usize),
    Api(String),
    /// A function in an imported script: (import index, name).
    Imported(usize, String),
}

/// Kind of a single, fully known type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Number,
    String,
    Bool,
    None,
    List,
    Object,
    Func,
    Module,
}

impl Kind {
    pub fn noun(self) -> &'static str {
        match self {
            Kind::Number => "a number",
            Kind::String => "a string",
            Kind::Bool => "a bool",
            Kind::None => "none",
            Kind::List => "a list",
            Kind::Object => "an object",
            Kind::Func => "a function",
            Kind::Module => "an imported script",
        }
    }
    pub fn plural(self) -> &'static str {
        match self {
            Kind::Number => "Numbers",
            Kind::String => "Strings",
            Kind::Bool => "Bools",
            Kind::None => "`none`",
            Kind::List => "Lists",
            Kind::Object => "Objects",
            Kind::Func => "Functions",
            Kind::Module => "Imported scripts",
        }
    }
    /// The catalog's receiver name for methods.
    pub fn receiver(self) -> Option<&'static str> {
        match self {
            Kind::String => Some("string"),
            Kind::List => Some("list"),
            Kind::Object => Some("object"),
            _ => None,
        }
    }
}

const MAX_DEPTH: usize = 4;

impl Ty {
    pub fn list(elem: Ty) -> Ty {
        Ty::List(Box::new(elem))
    }

    /// Normalized union: flattened, deduplicated, `Never` dropped; any
    /// `Unknown` member makes the whole thing `Unknown`.
    pub fn union(a: Ty, b: Ty) -> Ty {
        let mut members: Vec<Ty> = Vec::new();
        for t in [a, b] {
            match t {
                Ty::Union(v) => members.extend(v),
                Ty::Never => {}
                t => members.push(t),
            }
        }
        let mut out: Vec<Ty> = Vec::new();
        for t in members {
            if t == Ty::Unknown {
                return Ty::Unknown;
            }
            // Lists merge their element types.
            if let Ty::List(e) = &t {
                if let Some(Ty::List(existing)) = out.iter_mut().find(|x| matches!(x, Ty::List(_))) {
                    let merged = Ty::union((**existing).clone(), (**e).clone());
                    **existing = merged;
                    continue;
                }
            }
            if !out.contains(&t) {
                out.push(t);
            }
        }
        match out.len() {
            0 => Ty::Never,
            1 => out.pop().unwrap(),
            _ => Ty::Union(out),
        }
        .capped(0)
    }

    /// Replace anything nested deeper than MAX_DEPTH with Unknown (keeps
    /// self-referential assignments like `x = [x]` from growing forever).
    fn capped(self, depth: usize) -> Ty {
        if depth > MAX_DEPTH {
            return Ty::Unknown;
        }
        match self {
            Ty::List(e) => Ty::List(Box::new(e.capped(depth + 1))),
            Ty::Union(v) => Ty::Union(v.into_iter().map(|t| t.capped(depth + 1)).collect()),
            Ty::Object(Shape::Literal(fields)) => {
                Ty::Object(Shape::Literal(fields.into_iter().map(|(k, t)| (k, t.capped(depth + 1))).collect()))
            }
            t => t,
        }
    }

    /// Never -> Unknown, recursively. Applied once inference is done.
    pub fn settled(self) -> Ty {
        match self {
            Ty::Never => Ty::Unknown,
            Ty::List(e) => Ty::List(Box::new(e.settled())),
            Ty::Union(v) => v.into_iter().fold(Ty::Never, |acc, t| Ty::union(acc, t.settled())).never_unknown(),
            Ty::Object(Shape::Literal(fields)) => Ty::Object(Shape::Literal(fields.into_iter().map(|(k, t)| (k, t.settled())).collect())),
            t => t,
        }
    }

    fn never_unknown(self) -> Ty {
        if self == Ty::Never { Ty::Unknown } else { self }
    }

    /// Parse a type as the catalog writes it: "object or none", "list[string]".
    /// Objects get the shape of `owner`'s documented return fields.
    pub fn from_doc(s: &str, owner: Option<&str>) -> Ty {
        let mut out = Ty::Never;
        for part in s.split(" or ") {
            let part = part.trim();
            let t = match part {
                "number" => Ty::Number,
                "string" => Ty::String,
                "bool" => Ty::Bool,
                "none" => Ty::None,
                "list" => Ty::list(Ty::Unknown),
                "object" | "connection" => Ty::Object(owner.map(|o| Shape::Api(o.to_string())).unwrap_or(Shape::Unknown)),
                "function" => Ty::Unknown,
                _ => {
                    if let Some(inner) = part.strip_prefix("list[").and_then(|r| r.strip_suffix(']')) {
                        Ty::list(Ty::from_doc(inner, owner))
                    } else {
                        Ty::Unknown
                    }
                }
            };
            out = Ty::union(out, t);
        }
        out.never_unknown()
    }

    /// The single kind this value certainly has, if any.
    pub fn kind(&self) -> Option<Kind> {
        match self {
            Ty::Number => Some(Kind::Number),
            Ty::String => Some(Kind::String),
            Ty::Bool => Some(Kind::Bool),
            Ty::None => Some(Kind::None),
            Ty::List(_) => Some(Kind::List),
            Ty::Object(_) => Some(Kind::Object),
            Ty::Func(_) => Some(Kind::Func),
            Ty::Module(_) => Some(Kind::Module),
            _ => None,
        }
    }

    /// Every kind this value may have, or None when that isn't known.
    pub fn kinds(&self) -> Option<Vec<Kind>> {
        match self {
            Ty::Union(v) => v.iter().map(|t| t.kind()).collect(),
            Ty::Unknown | Ty::Never => None,
            t => t.kind().map(|k| vec![k]),
        }
    }

    /// The members that aren't `none` (for `x.field` on "object or none").
    pub fn without_none(&self) -> Ty {
        match self {
            Ty::Union(v) => v.iter().filter(|t| **t != Ty::None).cloned().fold(Ty::Never, Ty::union).never_unknown(),
            t => t.clone(),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Ty::Unknown | Ty::Never => "unknown".into(),
            Ty::Number => "number".into(),
            Ty::String => "string".into(),
            Ty::Bool => "bool".into(),
            Ty::None => "none".into(),
            Ty::List(e) => match **e {
                Ty::Unknown | Ty::Never => "list".into(),
                ref e => format!("list[{}]", e.display()),
            },
            Ty::Object(Shape::Error) => "error".into(),
            Ty::Object(_) => "object".into(),
            Ty::Func(_) => "function".into(),
            Ty::Module(_) => "script".into(),
            Ty::Union(v) => v.iter().map(|t| t.display()).collect::<Vec<_>>().join(" or "),
        }
    }

    /// Whether a value of this type may be accepted where the catalog's
    /// `expected` type ("string", "number or string", "connection", ...) is
    /// documented. Unknown or partly unknown values are always accepted, and
    /// so is `none` (several calls take it to mean "nothing", like
    /// `ui_progress(none)`).
    pub fn fits(&self, expected: &str) -> bool {
        let Some(kinds) = self.kinds() else { return true };
        let allowed: Vec<Option<Kind>> = expected
            .split(" or ")
            .map(|p| match p.trim() {
                "number" => Some(Kind::Number),
                "string" => Some(Kind::String),
                "bool" => Some(Kind::Bool),
                "list" => Some(Kind::List),
                "object" | "connection" => Some(Kind::Object),
                "function" => Some(Kind::Func),
                _ => None, // any, or something we don't model
            })
            .collect();
        if allowed.iter().any(|a| a.is_none()) {
            return true;
        }
        kinds.iter().all(|k| *k == Kind::None || allowed.contains(&Some(*k)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unions_normalize() {
        assert_eq!(Ty::union(Ty::Number, Ty::Number), Ty::Number);
        assert_eq!(Ty::union(Ty::Never, Ty::String), Ty::String);
        assert_eq!(Ty::union(Ty::Number, Ty::Unknown), Ty::Unknown);
        assert_eq!(Ty::union(Ty::list(Ty::Number), Ty::list(Ty::String)), Ty::list(Ty::Union(vec![Ty::Number, Ty::String])));
        assert_eq!(Ty::union(Ty::Number, Ty::String).display(), "number or string");
    }

    #[test]
    fn parses_doc_types() {
        assert_eq!(Ty::from_doc("object or none", Some("get_key")), Ty::Union(vec![Ty::Object(Shape::Api("get_key".into())), Ty::None]));
        assert_eq!(Ty::from_doc("list[string]", None), Ty::list(Ty::String));
        assert_eq!(Ty::from_doc("any", None), Ty::Unknown);
        assert_eq!(Ty::from_doc("list", None).display(), "list");
    }

    #[test]
    fn fits_is_lenient() {
        assert!(Ty::Number.fits("number or string"));
        assert!(!Ty::Number.fits("string"));
        assert!(Ty::None.fits("string"));
        assert!(Ty::Unknown.fits("string"));
        assert!(Ty::Union(vec![Ty::Number, Ty::Unknown]).fits("string"));
        assert!(Ty::Object(Shape::Unknown).fits("connection"));
        assert!(Ty::Number.fits("any"));
    }

    #[test]
    fn depth_is_capped() {
        let mut t = Ty::Number;
        for _ in 0..10 {
            t = Ty::union(Ty::list(t.clone()), Ty::Number);
        }
        assert!(format!("{t:?}").contains("Unknown"));
    }
}
