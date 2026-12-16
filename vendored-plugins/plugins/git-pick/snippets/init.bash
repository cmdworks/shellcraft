# Alt-G: pick and insert a git branch/ref (git-pick plugin)
if [[ $- == *i* ]] && command -v shellcraft >/dev/null; then
  _sc_git_widget() {
    local sel
    sel=$(command shellcraft git-pick) || return
    READLINE_LINE="${READLINE_LINE:0:$READLINE_POINT}${sel}${READLINE_LINE:$READLINE_POINT}"
    READLINE_POINT=$(( READLINE_POINT + ${#sel} ))
  }
  bind -x '"\eg": _sc_git_widget'
fi
