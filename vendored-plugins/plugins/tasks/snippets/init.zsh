# Alt-T: pick and insert a project task (tasks plugin)
if [[ -o interactive ]] && command -v shellcraft >/dev/null; then
  _sc_task_widget() {
    local sel
    sel=$(command shellcraft tasks --query "$LBUFFER") || return
    LBUFFER="$sel"
    zle reset-prompt
  }
  zle -N _sc_task_widget
  bindkey '\et' _sc_task_widget
fi
