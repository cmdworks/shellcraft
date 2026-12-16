# Alt-G: pick and insert a git branch/ref (git-pick plugin)
if [[ -o interactive ]] && command -v shellcraft >/dev/null; then
  _sc_git_widget() {
    local sel
    sel=$(command shellcraft git-pick) || return
    LBUFFER="${LBUFFER}${sel}"
    zle reset-prompt
  }
  zle -N _sc_git_widget
  bindkey '\eg' _sc_git_widget
fi
