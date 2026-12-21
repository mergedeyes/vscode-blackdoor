" Vim indent file for Blackdoor BDScript (.bd)
" Maintainer: https://github.com/mergedeyes/vscode-blackdoor
"
" One level in after a line that opens a block (`if x:`), one level out after
" `return`, `break`, `continue`, `pass` and `exit()`, and `elif`, `else` and
" `catch` line up with their `if` or `try`. Inside brackets, lines line up
" with the first item.

if exists("b:did_indent")
  finish
endif
let b:did_indent = 1

setlocal autoindent
setlocal indentexpr=GetBlackdoorIndent(v:lnum)
setlocal indentkeys+=<:>,=elif,=else,=catch

let b:undo_indent = "setlocal autoindent< indentexpr< indentkeys<"

if exists("*GetBlackdoorIndent")
  finish
endif

let s:cpo_save = &cpo
set cpo&vim

function! s:Skip() abort
  return synIDattr(synID(line('.'), col('.'), 0), 'name') =~? 'string\|comment'
endfunction

" The unclosed bracket before line {lnum}, as [line, col], or [0, 0].
function! s:OpenBracket(lnum) abort
  call cursor(a:lnum, 1)
  return searchpairpos('[([{]', '', '[)\]}]', 'bnW', 's:Skip()', max([1, a:lnum - 100]))
endfunction

" The first line of the statement that line {lnum} belongs to.
function! s:StatementStart(lnum) abort
  let l = a:lnum
  let [bl, _] = s:OpenBracket(l)
  while bl > 0 && bl < l
    let l = bl
    let [bl, _] = s:OpenBracket(l)
  endwhile
  return l
endfunction

" The previous line that holds code.
function! s:PrevCode(lnum) abort
  let l = prevnonblank(a:lnum - 1)
  while l > 0 && getline(l) =~ '^\s*#'
    let l = prevnonblank(l - 1)
  endwhile
  return l
endfunction

let s:terminator = '^\s*\%(\<\%(return\|break\|continue\|pass\)\>.*\|exit()\s*\%(#.*\)\=\)$'

" The indentation of the nearest earlier line starting with {openers} that
" is outside the blocks in between and indented no deeper than {limit}, or -1.
function! s:FindOpener(lnum, openers, limit) abort
  let outer = 1000000
  let l = s:PrevCode(a:lnum)
  while l > 0
    let l = s:StatementStart(l)
    let ind = indent(l)
    if ind < outer
      if ind <= a:limit && getline(l) =~ '^\s*\<\%(' . a:openers . '\)\>'
        return ind
      endif
      let outer = ind
    endif
    let l = s:PrevCode(l)
  endwhile
  return -1
endfunction

" Where `else` or `catch` on line {lnum} lines up. After `return` (or
" `break`, ...) the block around it is over, so an opener further out than
" that block comes first.
function! s:OpenerIndent(lnum, openers) abort
  let p = s:PrevCode(a:lnum)
  if p > 0 && getline(s:StatementStart(p)) =~ s:terminator
    let found = s:FindOpener(a:lnum, a:openers, indent(s:StatementStart(p)) - 2 * shiftwidth())
    if found >= 0
      return found
    endif
  endif
  return s:FindOpener(a:lnum, a:openers, 1000000)
endfunction

function! GetBlackdoorIndent(lnum) abort
  let line = getline(a:lnum)

  let [bl, bc] = s:OpenBracket(a:lnum)
  if bl > 0
    if line =~ '^\s*[)\]}]'
      return indent(s:StatementStart(bl))
    endif
    let rest = strpart(getline(bl), bc)
    if rest =~ '^\s*\%(#.*\)\=$'
      return indent(s:StatementStart(bl)) + shiftwidth()
    endif
    return bc + strlen(matchstr(rest, '^\s*'))
  endif

  if line =~ '^\s*\<\%(elif\|else\)\>'
    return max([0, s:OpenerIndent(a:lnum, 'if\|elif')])
  endif
  if line =~ '^\s*\<catch\>'
    return max([0, s:OpenerIndent(a:lnum, 'try')])
  endif

  let p = s:PrevCode(a:lnum)
  if p == 0
    return 0
  endif
  let start = s:StatementStart(p)
  let pline = getline(start)
  if getline(p) =~ ':\s*\%(#.*\)\=$' && pline =~ '^\s*\<\%(func\|if\|elif\|else\|while\|for\|try\|catch\|render\)\>'
    return indent(start) + shiftwidth()
  endif
  if pline =~ s:terminator
    return max([0, indent(start) - shiftwidth()])
  endif
  return indent(start)
endfunction

let &cpo = s:cpo_save
unlet s:cpo_save
