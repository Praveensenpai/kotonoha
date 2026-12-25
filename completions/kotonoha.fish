# Fish completion for kotonoha
complete -c kotonoha -s b -l bundle -d "Pre-save video into lightweight .koto package" -r -F
complete -c kotonoha -s B -l bundles -d "View, inspect and manage saved .koto bundles"
complete -c kotonoha -s C -l clean-bundled -l clean-sources -l clean -d "Remove original source files of bundled media"
complete -c kotonoha -s c -l config -d "Interactive TUI configuration manager"
complete -c kotonoha -s S -l show-config -d "Display active configuration settings"
complete -c kotonoha -s i -l inspect -d "Inspect sentences in media/koto file" -r -F
complete -c kotonoha -s e -l explore -d "Explore sentences sorted by difficulty (i+0 → i+n)" -r -F
complete -c kotonoha -s k -l manage-known -d "View & remove words from known database"
complete -c kotonoha -s m -l manage-mined -d "View & remove words from mined list"
complete -c kotonoha -s I -l manage-ignored -d "View & remove words from ignore list"
complete -c kotonoha -s s -l sync -d "Push locally mined cards to Anki"
complete -c kotonoha -s q -l queue -d "Review & mine queued mpv moments (Shift+Q in mpv)"
complete -c kotonoha -l reports -d "Inspect or clear reported mining cards" -x -a "--json --clear --help"
complete -c kotonoha -s u -l update -d "Check for and install the latest release"
complete -c kotonoha -s f -l force -d "Force re-bundling or overwriting"
complete -c kotonoha -s v -s V -l version -d "Print version information"
complete -c kotonoha -s h -l help -d "Show help information"
complete -c kotonoha -l completions -d "Generate shell completions" -x -a "bash zsh fish"
complete -c kotonoha -l doctor -d "Check setup without changing files"
complete -c kotonoha -n "__fish_use_subcommand" -a doctor -d "Check setup"
complete -c kotonoha -n "contains -- doctor (commandline -opc); or contains -- --doctor (commandline -opc)" -l json -d "Output JSON" -f
