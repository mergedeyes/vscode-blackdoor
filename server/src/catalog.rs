//! The API catalog, generated from the extension's TypeScript catalog
//! (`npm run catalog` writes catalog.json) and embedded at compile time.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Param {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: Option<String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub choices: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Prop {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
}

#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Cost {
    Ticks { ticks: u32 },
    Free,
    Builtin,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Func {
    pub name: String,
    /// "function" or "method".
    pub kind: String,
    /// API category, or the receiver type ("string", "list", "object") for methods.
    pub category: String,
    pub overloads: Vec<Vec<String>>,
    pub params: Vec<Param>,
    pub summary: String,
    pub returns: Option<String>,
    #[serde(default)]
    pub return_props: Vec<Prop>,
    pub cost: Option<Cost>,
    pub detail: String,
    pub cost_line: Option<String>,
    pub markdown: String,
}

impl Func {
    /// Ticks this call adds on top of the statement baseline (0 for free and builtin calls).
    pub fn extra_ticks(&self) -> u32 {
        match self.cost {
            Some(Cost::Ticks { ticks }) => ticks,
            _ => 0,
        }
    }
    /// Allowed inside `render:`: free API calls and language builtins.
    pub fn render_safe(&self) -> bool {
        matches!(self.cost, Some(Cost::Free) | Some(Cost::Builtin) | None)
    }
    /// Argument counts of the documented call shapes, ascending.
    pub fn arities(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.overloads.iter().map(|o| o.len()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    /// The parameter documented at `index` in a call with `argc` arguments.
    pub fn param_at(&self, index: usize, argc: usize) -> Option<&Param> {
        let shape = self
            .overloads
            .iter()
            .find(|o| o.len() == argc)
            .or_else(|| self.overloads.iter().filter(|o| o.len() > index).min_by_key(|o| o.len()))?;
        let name = shape.get(index)?;
        self.params.iter().find(|p| &p.name == name).or_else(|| {
            // A literal placeholder ("user@host") stands for the parameter that
            // other shapes name at the same position.
            self.overloads.iter().filter_map(|o| o.get(index)).find_map(|n| self.params.iter().find(|p| &p.name == n))
        })
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct Keyword {
    pub name: String,
    pub description: String,
    pub markdown: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Property {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub markdown: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Event {
    pub name: String,
    pub description: String,
    /// What `get_event_payload()` and a daemon callback receive.
    #[serde(default)]
    pub payload: Vec<Prop>,
}

impl Event {
    pub fn markdown(&self) -> String {
        let payload = if self.payload.is_empty() {
            "No payload.".to_string()
        } else {
            let fields: Vec<String> = self.payload.iter().map(|p| format!("`{}` {}", p.name, p.ty)).collect();
            format!("**Payload:** {}", fields.join(" · "))
        };
        format!("```blackdoor\nevent \"{}\"\n```\n\n{}\n\n{payload}", self.name, self.description)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub functions: Vec<Func>,
    pub methods: Vec<Func>,
    pub keywords: Vec<Keyword>,
    pub colors: Vec<String>,
    pub color_markdown: HashMap<String, String>,
    pub properties: Vec<Property>,
    pub error_props: Vec<Prop>,
    pub events: Vec<Event>,
    #[serde(skip)]
    function_index: HashMap<String, usize>,
    #[serde(skip)]
    method_index: HashMap<String, Vec<usize>>,
    #[serde(skip)]
    property_index: HashMap<String, usize>,
}

impl Catalog {
    fn load() -> Catalog {
        let mut c: Catalog = serde_json::from_str(include_str!("../catalog.json")).expect("catalog.json is valid");
        c.function_index = c.functions.iter().enumerate().map(|(i, f)| (f.name.clone(), i)).collect();
        for (i, m) in c.methods.iter().enumerate() {
            c.method_index.entry(m.name.clone()).or_default().push(i);
        }
        c.property_index = c.properties.iter().enumerate().map(|(i, p)| (p.name.clone(), i)).collect();
        c
    }

    pub fn function(&self, name: &str) -> Option<&Func> {
        self.function_index.get(name).map(|&i| &self.functions[i])
    }
    /// Every receiver variant of a method name (`contains` exists on strings and lists).
    pub fn methods_named(&self, name: &str) -> Vec<&Func> {
        self.method_index.get(name).map(|v| v.iter().map(|&i| &self.methods[i]).collect()).unwrap_or_default()
    }
    pub fn method(&self, receiver: &str, name: &str) -> Option<&Func> {
        self.methods_named(name).into_iter().find(|m| m.category == receiver)
    }
    pub fn methods_of(&self, receiver: &str) -> impl Iterator<Item = &Func> {
        self.methods.iter().filter(move |m| m.category == receiver)
    }
    pub fn property(&self, name: &str) -> Option<&Property> {
        self.property_index.get(name).map(|&i| &self.properties[i])
    }
    pub fn event(&self, name: &str) -> Option<&Event> {
        self.events.iter().find(|e| e.name == name)
    }
    pub fn keyword(&self, name: &str) -> Option<&Keyword> {
        self.keywords.iter().find(|k| k.name == name)
    }
    pub fn is_color(&self, name: &str) -> bool {
        self.colors.iter().any(|c| c == name)
    }
}

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(Catalog::load);

pub fn catalog() -> &'static Catalog {
    &CATALOG
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_indexes() {
        let c = catalog();
        assert!(c.functions.len() > 150);
        let connect = c.function("connect").unwrap();
        assert_eq!(connect.arities(), vec![2, 3]);
        assert_eq!(connect.extra_ticks(), 5);
        assert!(!connect.render_safe());
        assert!(c.function("term_write").unwrap().render_safe());
        assert!(c.function("len").unwrap().render_safe());
        assert!(!c.function("rand_int").unwrap().render_safe());
        assert_eq!(c.methods_named("contains").len(), 2);
        assert_eq!(c.function("encode").unwrap().params[0].choices, vec!["base64", "hex", "rot13", "url"]);
        assert!(c.events.iter().any(|e| e.name == "interval"));
    }

    #[test]
    fn param_at_handles_shapes() {
        let c = catalog();
        let dl = c.function("daemon_listen").unwrap();
        assert_eq!(dl.param_at(1, 2).unwrap().name, "callback");
        assert_eq!(dl.param_at(1, 3).unwrap().name, "arg");
        assert_eq!(dl.param_at(2, 3).unwrap().name, "callback");
    }
}
