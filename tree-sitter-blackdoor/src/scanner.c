// External scanner for BDScript: the logical line ends and the indentation
// blocks, like the language server's lexer (server/src/syntax.rs).
//
// Newlines are whitespace to the grammar; this scanner turns them into
// NEWLINE, INDENT and DEDENT tokens where the grammar expects one. Inside
// brackets the grammar expects none, so a bracket continues the line. Lines
// that hold only a comment don't count for indentation. A tab advances to the
// next multiple of 4 columns, as in the game.

#include "tree_sitter/array.h"
#include "tree_sitter/parser.h"

#include <stdint.h>

enum TokenType {
  NEWLINE,
  INDENT,
  DEDENT,
  // Never used by a rule: only valid while the parser recovers from an error.
  ERROR_SENTINEL,
};

typedef struct {
  Array(uint16_t) indents;
} Scanner;

static inline void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

bool tree_sitter_blackdoor_external_scanner_scan(void *payload, TSLexer *lexer, const bool *valid_symbols) {
  Scanner *scanner = (Scanner *)payload;
  if (valid_symbols[ERROR_SENTINEL]) {
    return false;
  }

  // Every token here is zero-width: the whitespace and comments looked at
  // below are left to the grammar's extras.
  lexer->mark_end(lexer);

  bool found_end_of_line = false;
  uint32_t indent = 0;
  int32_t first_comment_indent = -1;

  for (;;) {
    if (lexer->lookahead == '\n') {
      found_end_of_line = true;
      indent = 0;
      skip(lexer);
    } else if (lexer->lookahead == ' ') {
      indent++;
      skip(lexer);
    } else if (lexer->lookahead == '\t') {
      indent = (indent / 4 + 1) * 4;
      skip(lexer);
    } else if (lexer->lookahead == '\r' || lexer->lookahead == '\f') {
      indent = 0;
      skip(lexer);
    } else if (lexer->lookahead == '#') {
      // A comment after code on the same line: no line end yet.
      if (!found_end_of_line) {
        return false;
      }
      if (first_comment_indent == -1) {
        first_comment_indent = (int32_t)indent;
      }
      while (lexer->lookahead && lexer->lookahead != '\n') {
        skip(lexer);
      }
      skip(lexer);
      indent = 0;
    } else if (lexer->eof(lexer)) {
      indent = 0;
      found_end_of_line = true;
      break;
    } else {
      break;
    }
  }

  if (!found_end_of_line) {
    return false;
  }

  uint16_t current = scanner->indents.size > 0 ? *array_back(&scanner->indents) : 0;
  if (valid_symbols[INDENT] && indent > current) {
    array_push(&scanner->indents, (uint16_t)indent);
    lexer->result_symbol = INDENT;
    return true;
  }
  // A comment indented like the block still belongs to it: close the block
  // after the comment.
  if (valid_symbols[DEDENT] && indent < current && first_comment_indent < (int32_t)current && scanner->indents.size > 1) {
    array_pop(&scanner->indents);
    lexer->result_symbol = DEDENT;
    return true;
  }
  if (valid_symbols[NEWLINE]) {
    lexer->result_symbol = NEWLINE;
    return true;
  }
  return false;
}

unsigned tree_sitter_blackdoor_external_scanner_serialize(void *payload, char *buffer) {
  Scanner *scanner = (Scanner *)payload;
  unsigned size = 0;
  // The outermost level (0) is implied.
  for (uint32_t i = 1; i < scanner->indents.size && size + 2 <= TREE_SITTER_SERIALIZATION_BUFFER_SIZE; i++) {
    uint16_t value = scanner->indents.contents[i];
    buffer[size++] = (char)(value & 0xff);
    buffer[size++] = (char)(value >> 8);
  }
  return size;
}

void tree_sitter_blackdoor_external_scanner_deserialize(void *payload, const char *buffer, unsigned length) {
  Scanner *scanner = (Scanner *)payload;
  array_clear(&scanner->indents);
  array_push(&scanner->indents, 0);
  for (unsigned i = 0; i + 1 < length; i += 2) {
    uint16_t value = (uint16_t)((uint8_t)buffer[i] | ((uint16_t)(uint8_t)buffer[i + 1] << 8));
    array_push(&scanner->indents, value);
  }
}

void *tree_sitter_blackdoor_external_scanner_create(void) {
  Scanner *scanner = ts_calloc(1, sizeof(Scanner));
  array_init(&scanner->indents);
  tree_sitter_blackdoor_external_scanner_deserialize(scanner, NULL, 0);
  return scanner;
}

void tree_sitter_blackdoor_external_scanner_destroy(void *payload) {
  Scanner *scanner = (Scanner *)payload;
  array_delete(&scanner->indents);
  ts_free(scanner);
}
