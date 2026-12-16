# Alt-G: pick and insert a git branch/ref (git-pick plugin)
if status is-interactive; and command -q shellcraft
  function _sc_git_widget
    set -l sel (command shellcraft git-pick)
    if test -n "$sel"
      commandline -i -- $sel
    end
    commandline -f repaint
  end
  bind \eg _sc_git_widget
end
