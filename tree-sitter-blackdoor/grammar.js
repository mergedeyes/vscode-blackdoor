/**
 * @file Tree-sitter grammar for Blackdoor's BDScript (.bd), language v2
 * @license GPL-3.0-only
 *
 * Follows the language server's parser (server/src/parser.rs): Python-style
 * indentation, strings that end on their line, `;` between simple
 * statements, `if x: return` on one line, and `render:` blocks, where
 * `render` is otherwise a plain name. Newlines inside brackets continue the
 * line.
 */

/// <reference types="tree-sitter-cli/dsl" />
// @ts-check

const PREC = {
  ternary: 1,
  or: 2,
  and: 3,
  not: 4,
  compare: 5,
  bit_or: 6,
  bit_xor: 7,
  bit_and: 8,
  shift: 9,
  plus: 10,
  times: 11,
  unary: 12,
  call: 13,
};

/**
 * @param {RuleOrLiteral} rule
 * @param {RuleOrLiteral} sep
 */
const sep1 = (rule, sep) => seq(rule, repeat(seq(sep, rule)));

/** Comma-separated, with an optional trailing comma. @param {RuleOrLiteral} rule */
const commaList = (rule) => optional(seq(sep1(rule, ','), optional(',')));

module.exports = grammar({
  name: 'blackdoor',

  externals: ($) => [$._newline, $._indent, $._dedent, $._error_sentinel],

  extras: ($) => [$.comment, /[\s\f\uFEFF\u2060\u200B]|\r?\n/],

  word: ($) => $.identifier,

  supertypes: ($) => [$._simple_statement, $._compound_statement, $._expression, $._primary_expression],

  rules: {
    module: ($) => repeat($._statement),

    _statement: ($) => choice($._simple_statements, $._compound_statement),

    _simple_statements: ($) => seq(sep1($._simple_statement, ';'), optional(';'), $._newline),

    _simple_statement: ($) =>
      choice(
        $.var_declaration,
        $.return_statement,
        $.break_statement,
        $.continue_statement,
        $.pass_statement,
        $.import_statement,
        $.assignment,
        $.augmented_assignment,
        $.expression_statement,
      ),

    var_declaration: ($) => seq('var', field('name', $.identifier), optional(seq('=', field('value', $._expression)))),

    return_statement: ($) => seq('return', optional($._expression)),

    break_statement: (_) => 'break',

    continue_statement: (_) => 'continue',

    pass_statement: (_) => 'pass',

    import_statement: ($) => seq('import', field('path', $.string), optional(seq('as', field('alias', $.identifier)))),

    assignment: ($) => seq(field('left', $._expression), '=', field('right', $._expression)),

    // `*=`, `/=` and `%=` parse (the language server reports them) so the
    // rest of the line still highlights.
    augmented_assignment: ($) =>
      seq(field('left', $._expression), field('operator', choice('+=', '-=', '*=', '/=', '%=')), field('right', $._expression)),

    expression_statement: ($) => $._expression,

    _compound_statement: ($) =>
      choice($.if_statement, $.while_statement, $.for_statement, $.function_definition, $.try_statement, $.render_statement),

    if_statement: ($) =>
      seq(
        'if',
        field('condition', $._expression),
        ':',
        field('consequence', $._suite),
        repeat(field('alternative', $.elif_clause)),
        optional(field('alternative', $.else_clause)),
      ),

    elif_clause: ($) => seq('elif', field('condition', $._expression), ':', field('consequence', $._suite)),

    else_clause: ($) => seq('else', ':', field('body', $._suite)),

    while_statement: ($) => seq('while', field('condition', $._expression), ':', field('body', $._suite)),

    for_statement: ($) =>
      seq('for', field('left', $.identifier), 'in', field('right', $._expression), ':', field('body', $._suite)),

    function_definition: ($) =>
      seq('func', field('name', $.identifier), field('parameters', $.parameters), ':', field('body', $._suite)),

    parameters: ($) => seq('(', commaList(choice($.identifier, $.default_parameter)), ')'),

    default_parameter: ($) => seq(field('name', $.identifier), '=', field('value', $._expression)),

    try_statement: ($) => seq('try', ':', field('body', $._suite), optional(field('handler', $.catch_clause))),

    catch_clause: ($) => seq('catch', optional(field('name', $.identifier)), ':', field('body', $._suite)),

    render_statement: ($) => seq('render', ':', field('body', $._suite)),

    // A block: simple statements on the header's line, or an indented block.
    _suite: ($) => choice(alias($._simple_statements, $.block), seq($._indent, $.block)),

    block: ($) => seq(repeat($._statement), $._dedent),

    // ---- expressions --------------------------------------------------------

    _expression: ($) =>
      choice($.ternary_expression, $.boolean_operator, $.not_operator, $.comparison_operator, $.binary_operator, $.unary_operator, $._primary_expression),

    // `cond ? then : otherwise`: looser than `or`, nests to the right.
    ternary_expression: ($) =>
      prec.right(
        PREC.ternary,
        seq(field('condition', $._expression), '?', field('consequence', $._expression), ':', field('alternative', $._expression)),
      ),

    boolean_operator: ($) =>
      choice(
        prec.left(PREC.and, seq(field('left', $._expression), field('operator', 'and'), field('right', $._expression))),
        prec.left(PREC.or, seq(field('left', $._expression), field('operator', 'or'), field('right', $._expression))),
      ),

    not_operator: ($) => prec(PREC.not, seq('not', field('argument', $._expression))),

    comparison_operator: ($) =>
      prec.left(
        PREC.compare,
        seq(field('left', $._expression), field('operator', choice('==', '!=', '<', '<=', '>', '>=')), field('right', $._expression)),
      ),

    binary_operator: ($) => {
      /** @type {[number, string][]} */
      const table = [
        [PREC.bit_or, '|'],
        [PREC.bit_xor, '^'],
        [PREC.bit_and, '&'],
        [PREC.shift, '<<'],
        [PREC.shift, '>>'],
        [PREC.plus, '+'],
        [PREC.plus, '-'],
        [PREC.times, '*'],
        [PREC.times, '/'],
        [PREC.times, '%'],
      ];
      return choice(
        ...table.map(([p, op]) => prec.left(p, seq(field('left', $._expression), field('operator', op), field('right', $._expression)))),
      );
    },

    unary_operator: ($) => prec(PREC.unary, seq(field('operator', choice('-', '~')), field('argument', $._expression))),

    _primary_expression: ($) =>
      choice(
        $.identifier,
        alias('render', $.identifier),
        $.number,
        $.string,
        $.true,
        $.false,
        $.none,
        $.list,
        $.object,
        $.parenthesized_expression,
        $.call,
        $.attribute,
        $.subscript,
      ),

    call: ($) => prec(PREC.call, seq(field('function', $._primary_expression), field('arguments', $.argument_list))),

    argument_list: ($) => seq('(', commaList($._expression), ')'),

    attribute: ($) => prec(PREC.call, seq(field('object', $._primary_expression), '.', field('attribute', $.identifier))),

    subscript: ($) => prec(PREC.call, seq(field('value', $._primary_expression), '[', field('index', $._expression), ']')),

    parenthesized_expression: ($) => seq('(', $._expression, ')'),

    list: ($) => seq('[', commaList($._expression), ']'),

    object: ($) => seq('{', commaList($.pair), '}'),

    // Keys are strings, numbers or bare names (`{name: "x"}`, not a variable).
    pair: ($) => seq(field('key', choice($.string, $.number, alias($.identifier, $.key))), ':', field('value', $._expression)),

    // ---- tokens -------------------------------------------------------------

    identifier: (_) => /[A-Za-z_][A-Za-z0-9_]*/,

    number: (_) => /\d+(\.\d+)?/,

    true: (_) => 'true',

    false: (_) => 'false',

    none: (_) => 'none',

    // Strings end on their line; an unclosed one is an error.
    string: ($) =>
      choice(
        seq('"', repeat(choice(alias($._double_content, $.string_content), $.escape_sequence)), token.immediate('"')),
        seq("'", repeat(choice(alias($._single_content, $.string_content), $.escape_sequence)), token.immediate("'")),
      ),

    _double_content: (_) => token.immediate(prec(1, /[^"\\\r\n]+/)),

    _single_content: (_) => token.immediate(prec(1, /[^'\\\r\n]+/)),

    escape_sequence: (_) => token.immediate(/\\[^\r\n]/),

    comment: (_) => token(seq('#', /[^\r\n]*/)),
  },
});
