" Blackdoor BDScript (.bd). Vim and Neovim map *.bd to json on their own, so
" this sets the filetype outright instead of with :setfiletype.
autocmd BufRead,BufNewFile *.bd set filetype=blackdoor
