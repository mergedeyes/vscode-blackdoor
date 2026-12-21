" Vim filetype plugin for Blackdoor BDScript (.bd)
" Maintainer: https://github.com/mergedeyes/vscode-blackdoor

if exists("b:did_ftplugin")
  finish
endif
let b:did_ftplugin = 1

setlocal commentstring=#\ %s
setlocal comments=:#
" Blocks are indented; a tab counts as 4 columns in the game.
setlocal expandtab shiftwidth=4 softtabstop=4 tabstop=4
setlocal formatoptions-=t formatoptions+=croql
setlocal suffixesadd=.bd

let b:undo_ftplugin = "setlocal commentstring< comments< expandtab< shiftwidth< softtabstop< tabstop< formatoptions< suffixesadd<"
