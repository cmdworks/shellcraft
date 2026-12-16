# Alt-T: pick and insert a project task (tasks plugin)
if [[ $- == *i* ]] && command -v shellcraft >/dev/null; then
  _sc_task_widget() {
    local sel
    sel=$(command shellcraft tasks --query "$READLINE_LINE") || return
    READLINE_LINE="$sel"
    READLINE_POINT=${#READLINE_LINE}
  }
  bind -x '"\et": _sc_task_widget'
fi
