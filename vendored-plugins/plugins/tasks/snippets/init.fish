# Alt-T: pick and insert a project task (tasks plugin)
if status is-interactive; and command -q shellcraft
  function _sc_task_widget
    set -l sel (command shellcraft tasks --query (commandline))
    if test -n "$sel"
      commandline -r -- $sel
    end
    commandline -f repaint
  end
  bind \et _sc_task_widget
end
