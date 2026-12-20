use super::*;

fn diags(src: &str) -> Vec<String> {
    analyze(src, &NoImports)
        .diags
        .iter()
        .map(|d| format!("{}:{} [{}] {}", d.span.start.line + 1, d.span.start.col, d.code, d.message))
        .collect()
}

fn codes(src: &str) -> Vec<&'static str> {
    analyze(src, &NoImports).diags.iter().map(|d| d.code).collect()
}

fn ty_at(src: &str, line: u32, col: u32) -> String {
    let a = analyze(src, &NoImports);
    match a.ref_at(Pos::new(line, col)).map(|r| &r.target) {
        Some(Target::Decl(d)) => a.decls[*d].ty.display(),
        other => format!("{other:?}"),
    }
}

#[test]
fn clean_script_has_no_diagnostics() {
    let src = r#"# @param target "Server" default="10.0.0.5"
# @param verbose "Extra output" optional
var target = get_param("target")
var info = parse_target(target)

func try_login(conn, user="root"):
    var res = crack(conn, user)
    while not res.success:
        res = crack(conn, user)
    return res

func on_tick(payload):
    log(str(payload))

var conn = connect(info.host, 22)
if conn.user != "":
    for f in list_files(conn, "/home"):
        if f.type != "dir" and f.name.ends_with(".log"):
            scrub_log(conn, f.path, get_my_ip())
    var r = try_login(conn)
    log(r.password)
try:
    decrypt(conn, "/etc/secret.enc")
catch e:
    log("failed: " + e.message + " (line " + str(e.line) + ")")
daemon_listen("interval", 60, on_tick)
var panel = open_panel()
var score = 0
while true:
    var ev = get_event()
    render:
        var clicked = ev != none and ev.zone_id == "button"
        if clicked:
            score += 1
            term_write(str(score))
    if clicked:
        sleep(0.05)
"#;
    assert_eq!(diags(src), Vec::<String>::new());
}

#[test]
fn render_rejects_costed_calls_directly_and_through_functions() {
    let src = "func place():\n    var x = rand_int(0, 5)\n    return x\nfunc draw():\n    term_write(\"*\")\nopen_panel()\nwhile true:\n    render:\n        term_move(1, 2)\n        draw()\n        place()\n        sleep(1)\n";
    let d = diags(src);
    assert_eq!(d.len(), 2, "{d:#?}");
    assert!(d[0].starts_with("11:8 [render-cost] `place()` calls `rand_int()`"), "{}", d[0]);
    assert!(d[1].starts_with("12:8 [render-cost] `sleep()` costs ticks"), "{}", d[1]);
}

#[test]
fn render_without_panel() {
    assert_eq!(codes("render:\n    term_write(\"x\")\n"), vec!["render-no-panel"]);
    assert_eq!(codes("open_panel(\"log\")\nrender:\n    term_write(\"x\")\n"), vec!["render-no-panel"]);
    assert!(codes("open_panel(\"grid\")\nrender:\n    term_write(\"x\")\n").is_empty());
}

#[test]
fn prompt_must_stand_alone() {
    assert!(codes("var a = prompt(\"name?\")\nprompt(\"ok\")\na = prompt(\"x\")\n").is_empty());
    assert_eq!(codes("log(\"hi \" + prompt(\"name?\"))\n"), vec!["prompt-position"]);
}

#[test]
fn get_param_fallback_and_missing_param() {
    let src = "# @param port \"Port\" default=22\nvar p = get_param(\"port\", 80)\nvar t = get_param(\"target\")\nvar u = get_param(\"user\", \"root\")\n# @param late \"Not read\"\n";
    let d = diags(src);
    assert_eq!(d.len(), 3, "{d:#?}");
    assert!(d[0].contains("[param-fallback]") && d[0].contains("line 1"));
    assert!(d[1].contains("[param-missing]") && d[1].contains("'target'"));
    assert!(d[2].starts_with("5:") && d[2].contains("[param-position]"));
}

#[test]
fn unknown_names_and_functions() {
    let d = diags("var x = 1\nlog(y)\ncrak(x)\nfoo()\nz = 3\n");
    assert_eq!(d.len(), 4, "{d:#?}");
    assert!(d[0].contains("Unknown name `y`"));
    assert!(d[1].contains("Unknown function `crak()`; did you mean `crack()`?"));
    assert!(d[2].contains("Unknown function `foo()`"));
    assert!(d[3].contains("`z` isn't declared"));
}

#[test]
fn block_scoped_variables_do_not_leak() {
    let d = diags("if true:\n    var x = 1\nlog(x)\nfor i in range(3):\n    pass\nlog(i)\n");
    assert_eq!(d.len(), 2, "{d:#?}");
    assert!(d[0].contains("declared inside the `if` block (line 2)"));
    assert!(d[1].contains("declared inside the `for` block (line 4)"));
}

#[test]
fn render_shares_the_surrounding_scope() {
    assert!(codes("open_panel()\nwhile true:\n    render:\n        var hit = true\n    if hit:\n        pass\n").is_empty());
}

#[test]
fn used_before_declared() {
    let d = diags("log(x)\nvar x = 1\n");
    assert_eq!(d.len(), 1);
    assert!(d[0].contains("used before it is declared (line 2)"));
}

#[test]
fn functions_see_later_globals_and_each_other() {
    assert!(codes("func a():\n    return b() + limit\nfunc b():\n    return 1\nvar limit = 3\nlog(a())\n").is_empty());
}

#[test]
fn redeclaration_and_shadowing() {
    let d = diags("var a = 1\nvar a = 2\nvar save = 3\nfunc f(x, x):\n    pass\nsave(\"a\", \"b\")\n");
    assert!(d.iter().any(|m| m.starts_with("2:4 [redeclared]")), "{d:#?}");
    assert!(d.iter().any(|m| m.starts_with("3:4 [shadows-api]")), "{d:#?}");
    assert!(d.iter().any(|m| m.contains("[redeclared]") && m.starts_with("4:10")), "{d:#?}");
    assert!(d.iter().any(|m| m.contains("[not-callable]") && m.contains("`save` is a number")), "{d:#?}");
}

#[test]
fn argument_counts() {
    let d = diags("connect(\"a\")\nfunc f(a, b=1):\n    pass\nf()\nf(1, 2, 3)\n\"x\".substr()\nui_progress(none)\n");
    assert_eq!(d.len(), 4, "{d:#?}");
    assert!(d[0].contains("`connect()` takes 2 or 3 arguments, but this call passes 1"));
    assert!(d[1].contains("`f(a, b=1)` takes 1 to 2 arguments, but this call passes 0"));
    assert!(d[2].contains("passes 3"));
    assert!(d[3].contains("`.substr()` takes 1 or 2 arguments"));
}

#[test]
fn log_takes_an_optional_color() {
    assert!(codes("log(\"hi\")\nlog(\"hi\", Color.green)\nlog(\"hi\", \"#ff8800\")\n").is_empty());
    assert_eq!(codes("log(\"hi\", Color.green, 1)\n"), vec!["arg-count"]);
}

#[test]
fn ternary_resolves_names_and_unions_branch_types() {
    assert!(codes("var inside = true\nlog(\"x\" + (inside ? \" (in)\" : \"\"), Color.cyan)\n").is_empty());
    assert_eq!(ty_at("var c = true\nvar a = c ? 1 : \"x\"\n", 1, 4), "number or string");
    assert_eq!(ty_at("var c = true\nvar b = c ? 1 : 2\n", 1, 4), "number");
    assert_eq!(codes("var c = true\nvar d = c ? missing : 1\n"), vec!["unknown-name"]);
}

#[test]
fn argument_types_and_choices() {
    let d = diags("connect(22, \"x\")\nencode(\"b32\", \"hi\")\nencode(\"hex\", \"hi\")\n");
    assert_eq!(d.len(), 3, "{d:#?}");
    assert!(d[0].contains("expects a string for `target`, but this is number"));
    assert!(d[1].contains("[arg-type]") && d[1].contains("`port`"));
    assert!(d[2].contains("has no kind \"b32\""));
}

#[test]
fn daemon_callbacks() {
    let src = "func ok(p):\n    pass\nfunc bad(a, b):\n    pass\ndaemon_listen(\"interval\", 60, ok)\ndaemon_listen(\"x\", ok())\ndaemon_listen(\"x\", bad)\ndaemon_listen(\"x\", log)\n";
    let d = diags(src);
    assert!(d.iter().any(|m| m.contains("[arg-count]") && m.starts_with("6:")), "{d:#?}");
    assert!(d.iter().any(|m| m.contains("[callback-params]")), "{d:#?}");
    assert!(d.iter().any(|m| m.contains("[callback-type]")), "{d:#?}");
    let d = diags("func ok(p):\n    pass\ndaemon_listen(\"x\", ok(1))\nfunc z():\n    pass\ndaemon_listen(\"x\", z())\n");
    assert!(d.iter().any(|m| m.contains("[callback-called]")), "{d:#?}");
}

#[test]
fn type_deduction() {
    let src = "var c = connect(\"1.2.3.4\", 22)\nvar files = list_files(c, \"/\")\nfor f in files:\n    var n = f.name\nvar k = get_key()\nvar l = [1, 2]\nvar s = \"a\" + 1\nfunc two():\n    return 2\nvar t = two()\n";
    assert_eq!(ty_at(src, 0, 4), "object");
    assert_eq!(ty_at(src, 1, 4), "list[object]");
    assert_eq!(ty_at(src, 3, 8), "string");
    assert_eq!(ty_at(src, 4, 4), "object or none");
    assert_eq!(ty_at(src, 5, 4), "list[number]");
    assert_eq!(ty_at(src, 6, 4), "string");
    assert_eq!(ty_at(src, 9, 4), "number");
}

#[test]
fn type_mismatches() {
    let d = diags(
        "var n = 5\nn.lower()\nvar s = \"x\"\ns.append(1)\nvar l = [1]\nlog(l.length)\nlog(s - 1)\nlog(n + none)\nlog(l[\"a\"])\nlog(-s)\n",
    );
    assert_eq!(d.len(), 7, "{d:#?}");
    assert!(d[0].contains("called on a number"));
    assert!(d[1].contains("Strings have no method `append()` (`append()` is a list method)"));
    assert!(d[2].contains("Lists have no field `length`; use `.size()`"));
    assert!(d[3].contains("`-` needs numbers, but the left side is a string"));
    assert!(d[4].contains("Can't add a number and none"));
    assert!(d[5].contains("indexed by number"));
    assert!(d[6].contains("Expected a number"));
}

#[test]
fn reassigned_variables_are_unions_and_not_flagged() {
    // `x` may be a number or a string: no error either way.
    assert!(codes("var x = 1\nif true:\n    x = \"a\"\nlog(x - 1)\nlog(x.upper())\n").is_empty());
}

#[test]
fn colors() {
    assert_eq!(codes("term_color(Color.amber)\n"), Vec::<&str>::new());
    assert_eq!(codes("term_color(Color.pink)\n"), vec!["unknown-color"]);
}

#[test]
fn undocumented_field_is_only_a_hint() {
    let a = analyze("var c = connect(\"a\", 22)\nlog(c.sucess)\n", &NoImports);
    assert_eq!(a.diags.len(), 1);
    assert_eq!(a.diags[0].severity, Severity::Hint);
}

#[test]
fn loop_costs() {
    let src = "while true:\n    var r = crack(c)\n    if r.success:\n        log(\"x\")\n    sleep(1)\n";
    let a = analyze(src, &NoImports);
    let c = a.loops[0].cost;
    // header 1 + var 1+3 + if-check 1 (+ log 1) + sleep 1
    assert_eq!((c.min, c.max, c.unbounded), (7, 8, false));
    let a = analyze("func f():\n    return crack(c)\nfor i in range(3):\n    f()\n    render:\n        term_write(\"x\")\n", &NoImports);
    let c = a.loops[0].cost;
    // header 1 + statement 1 + f's return 1+3; render: is free
    assert_eq!((c.min, c.max), (6, 6));
}

#[test]
fn imports_resolve_members() {
    struct One;
    impl ImportResolver for One {
        fn resolve(&self, name: &str) -> Option<(PathBuf, String)> {
            (name == "utils").then(|| (PathBuf::from("/w/utils.bd"), "func helper(a):\n    return a\nvar version = 2\n".to_string()))
        }
    }
    let a = analyze("import \"utils\" as u\nu.helper(1)\nu.nope()\nu.helper()\nimport \"missing\"\nanything()\n", &One);
    let d: Vec<&str> = a.diags.iter().map(|d| d.code).collect();
    assert_eq!(d, vec!["unknown-member", "arg-count"], "{:#?}", a.diags);
    assert!(a.imports[0].file.is_some());
    assert!(a.imports[1].file.is_none());
}

#[test]
fn visible_names_respect_scopes() {
    let src = "var a = 1\nfunc f(p):\n    var inner = 2\n    log(p)\nif a:\n    var b = 3\n    log(b)\nvar c = 4\n";
    let a = analyze(src, &NoImports);
    let names = |line, col| -> Vec<String> { a.visible_at(Pos::new(line, col)).iter().map(|&d| a.decls[d].name.clone()).collect() };
    let in_f = names(3, 8);
    assert!(in_f.contains(&"inner".to_string()) && in_f.contains(&"p".to_string()) && in_f.contains(&"c".to_string()));
    let in_if = names(6, 8);
    assert!(in_if.contains(&"b".to_string()) && !in_if.contains(&"c".to_string()) && !in_if.contains(&"inner".to_string()));
    let top = names(7, 0);
    assert!(!top.contains(&"b".to_string()) && top.contains(&"f".to_string()));
}
