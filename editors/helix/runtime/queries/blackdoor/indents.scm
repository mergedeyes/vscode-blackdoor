; Indentation for Helix. Blocks are indented after their header's `:` and
; keep going until the code is dedented; `return`, `break`, `continue` and
; `pass` end them.

[
  (if_statement)
  (elif_clause)
  (else_clause)
  (while_statement)
  (for_statement)
  (function_definition)
  (try_statement)
  (catch_clause)
  (render_statement)
  (list)
  (object)
  (argument_list)
  (parameters)
  (parenthesized_expression)
] @indent

[")" "]" "}"] @outdent

[
  (if_statement)
  (elif_clause)
  (else_clause)
  (while_statement)
  (for_statement)
  (function_definition)
  (try_statement)
  (catch_clause)
  (render_statement)
] @extend

[
  (return_statement)
  (break_statement)
  (continue_statement)
  (pass_statement)
] @extend.prevent-once
