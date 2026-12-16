# shell-helpers for zsh
take() { mkdir -p -- "$1" && cd -- "$1"; }
copypath() { command shellcraft copy --pwd; }
copyfile() { command shellcraft copy -- "$1"; }
