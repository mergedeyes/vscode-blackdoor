#!/usr/bin/env node
// Plain-Node checks for the vscode-free modules (run after `npm run compile`).
// No test framework: each check prints on failure and sets the exit code.

import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const require = createRequire(import.meta.url);
const lex = require(join(ROOT, "out", "lexical.js"));
const api = require(join(ROOT, "out", "data", "api.js"));
const render = require(join(ROOT, "out", "render.js"));

let failed = 0;
function check(name, fn) {
  try {
    fn();
  } catch (err) {
    failed++;
    console.error(`FAIL ${name}\n  ${err.message.split("\n").join("\n  ")}`);
  }
}

// contextAt
check("contextAt: code, string, comment", () => {
  const line = 'log("a # b") # real comment';
  assert.equal(lex.contextAt(line, 3), "code");
  assert.equal(lex.contextAt(line, 8), "string");
  assert.equal(lex.contextAt(line, 20), "comment");
  assert.equal(lex.contextAt("x = 'it\\'s' + y", 14), "code");
});

// classify
check("classify: call / method / property / plain", () => {
  const line = "var r = crack(conn); r.success; s.lower(); Color.red; x";
  const at = (w) => [line.indexOf(w), line.indexOf(w) + w.length];
  assert.deepEqual(lex.classify(line, ...at("crack")), { kind: "call" });
  assert.deepEqual(lex.classify(line, ...at("lower")), { kind: "method" });
  assert.deepEqual(lex.classify(line, ...at("success")), { kind: "property", receiver: "r" });
  assert.deepEqual(lex.classify(line, ...at("red")), { kind: "property", receiver: "Color" });
  assert.deepEqual(lex.classify(line, line.length - 1, line.length), { kind: "plain" });
});

// enclosingCall
check("enclosingCall: argument index", () => {
  assert.deepEqual(lex.enclosingCall("connect("), { name: "connect", isMethod: false, argIndex: 0 });
  assert.deepEqual(lex.enclosingCall('var c = connect("root@1.2.3.4", '), { name: "connect", isMethod: false, argIndex: 1 });
  assert.deepEqual(lex.enclosingCall('log(str(len([1, 2, 3])), "a, b", '), { name: "log", isMethod: false, argIndex: 2 });
  assert.deepEqual(lex.enclosingCall("s.substr(0, "), { name: "substr", isMethod: true, argIndex: 1 });
  assert.deepEqual(lex.enclosingCall('ui_form("T", [{name: "a", label: "b"}, '), { name: "ui_form", isMethod: false, argIndex: 1 });
});
check("enclosingCall: nothing to help with", () => {
  assert.equal(lex.enclosingCall("crack(conn)"), undefined);
  assert.equal(lex.enclosingCall("# connect("), undefined);
  assert.equal(lex.enclosingCall("if ("), undefined);
  assert.equal(lex.enclosingCall("func greet(name, "), undefined);
  assert.equal(lex.enclosingCall("var l = [1, "), undefined);
});

// scanDefinitions
check("scanDefinitions: funcs, vars, loop and catch names", () => {
  const src = [
    "# @param target \"Server\" default=\"10.0.0.1\"",
    "var target = get_param(\"target\")",
    "func greet(name, greeting=\"hi, there\"):  # comment",
    "    var msg = greeting + name",
    "    return msg",
    "for port in [22, 80]:",
    "    pass",
    "try:",
    "    crack(conn)",
    "catch e:",
    "    log(e.message)",
  ].join("\n");
  const d = lex.scanDefinitions(src);
  assert.deepEqual(d.functions, [
    { name: "greet", params: [{ name: "name" }, { name: "greeting", default: '"hi, there"' }], line: 2 },
  ]);
  assert.deepEqual(d.variables.map((v) => [v.name, v.topLevel]), [
    ["target", true], ["msg", false], ["port", false], ["e", false],
  ]);
});

// Catalog sanity
check("catalog: every function has a summary and a call shape", () => {
  for (const f of api.FUNCTIONS) {
    assert.ok(f.summary && f.summary.length > 5, `${f.name}: missing summary`);
    assert.ok(f.overloads.length > 0, `${f.name}: no overloads`);
  }
});
check("catalog: v2 builtins and API present, v1 leftovers gone", () => {
  for (const n of ["log", "range", "len", "str", "int", "type", "round", "floor", "ceil", "raise", "prompt",
    "get_param", "get_args", "exit", "term_write", "get_event", "daemon_listen", "ui_form"]) {
    assert.ok(api.FUNCTION_MAP.has(n), `missing ${n}`);
  }
  assert.deepEqual(api.FUNCTION_MAP.get("connect").overloads, [["target", "port"], ["target", "port", "credential"]]);
  assert.deepEqual(api.FUNCTION_MAP.get("pivot_clear").overloads, [[]]);
  assert.ok(api.KEYWORD_MAP.has("none") && !api.KEYWORD_MAP.has("null"));
});
check("catalog: aliases point at real functions", () => {
  for (const f of api.FUNCTIONS) if (f.aliasOf) assert.ok(api.FUNCTION_MAP.has(f.aliasOf), `${f.name} -> ${f.aliasOf}`);
});

// Rendering
check("render: overloads, cost, docs link", () => {
  const md = render.renderFunction(api.FUNCTION_MAP.get("crack"));
  assert.match(md, /crack\(conn\) -> object\ncrack\(conn, username\) -> object/);
  assert.match(md, /\+3 ticks · Auth/);
  assert.match(md, /\(https:\/\/blackdoor\.tools\/docs\/2\/api\/crack\/\)/);
  assert.match(render.renderFunction(api.FUNCTION_MAP.get("term_write")), /usable in `render:`/);
  assert.match(render.renderFunction(api.FUNCTION_MAP.get("decrypt")), /requires \*\*CryptoKit\*\* \(\$500\)/);
});

if (failed) {
  console.error(`${failed} check(s) failed`);
  process.exit(1);
}
console.log("lexical/catalog checks passed");
