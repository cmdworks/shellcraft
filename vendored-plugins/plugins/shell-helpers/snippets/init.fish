# shell-helpers for fish
function take
    mkdir -p -- $argv[1]; and cd -- $argv[1]
end
function copypath
    command shellcraft copy --pwd
end
function copyfile
    command shellcraft copy -- $argv[1]
end
