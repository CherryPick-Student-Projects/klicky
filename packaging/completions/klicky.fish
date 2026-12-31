# Static completions for Klicky's Linux/macOS CLI. Never invoke Klicky from here.
function __fish_klicky_using
    set -l words (commandline -opc)
    set -e words[1]
    for expected in $argv
        if not set -q words[1]; or test "$words[1]" != "$expected"
            return 1
        end
        set -e words[1]
    end
end

function __fish_klicky_at
    test (count (commandline -opc)) -eq (math 1 + (count $argv))
    and __fish_klicky_using $argv
end

function __fish_klicky_expects
    __fish_klicky_using audio select; or return 1
    set -l words (commandline -opc)
    set -l pending
    for word in $words[4..-1]
        # An ID can itself be --id, --backend or --. Consume values first.
        if test -n "$pending"
            set pending
        else if test "$word" = --
            return 1
        else if contains -- $word --backend --id
            set pending $word
        end
    end
    test "$pending" = "$argv[1]"
end

function __fish_klicky_select_option
    __fish_klicky_using audio select; or return 1
    if __fish_klicky_expects --backend
        not string match -q -- '-*' (commandline -ct)
    else
        not __fish_klicky_expects --id
    end
end

complete -c klicky -f
complete -c klicky -n 'not contains -- -- (commandline -opc); and not __fish_klicky_expects --id' -s h -l help -d 'Show help'
complete -c klicky -n __fish_klicky_at -s V -l version -d 'Show version'

set -l root '__fish_klicky_at; or __fish_klicky_at help'
complete -c klicky -n $root -a quiet -d 'Show or change live quiet reasons'
set -l quiet '__fish_klicky_at quiet; or __fish_klicky_at help quiet; or __fish_klicky_at quiet help'
complete -c klicky -n $quiet -a status -d 'Show confirmed quiet status'
complete -c klicky -n $quiet -a toggle-pause -d 'Toggle manual Pause'
complete -c klicky -n $quiet -a snooze -d 'Snooze for 1 to 1440 whole minutes'
complete -c klicky -n $quiet -a cancel-snooze -d 'Clear only Snooze'
complete -c klicky -n $quiet -a help -d 'Show quiet command help'
complete -c klicky -n $root -a audio -d 'Query or control audio output'
complete -c klicky -n $root -a update -d 'Check for a release or open the update route'
complete -c klicky -n $root -a start -d 'Start the daemon'
complete -c klicky -n $root -a stop -d 'Stop the daemon'
complete -c klicky -n $root -a list -d 'List sound packs'
complete -c klicky -n $root -a switch -d 'Switch sound pack'
complete -c klicky -n $root -a volume -d 'Set volume from 0.0 to 1.0'
complete -c klicky -n $root -a paths -d 'Show configuration and sound locations'
complete -c klicky -n '__fish_klicky_using paths' -l json -d 'Print structured paths'
complete -c klicky -n $root -a status -d 'Show playback and service state'
complete -c klicky -n $root -a pause -d 'Silence playback'
complete -c klicky -n $root -a resume -d 'Resume playback'
complete -c klicky -n $root -a validate-pack -d 'Check a sound-pack directory offline'
complete -c klicky -n '__fish_klicky_using validate-pack; and not contains -- --bounded (commandline -opc); and not contains -- -- (commandline -opc)' -l bounded -d 'Check proposed playback limits and report PCM usage'
complete -c klicky -n '__fish_klicky_at validate-pack; or __fish_klicky_at validate-pack --bounded; or __fish_klicky_at validate-pack --; or __fish_klicky_at validate-pack --bounded --' -a '(__fish_complete_directories (commandline -ct))'
complete -c klicky -n $root -a service -d 'Manage startup and the background service'
complete -c klicky -n $root -a help -d 'Show command help'

set -l audio '__fish_klicky_at audio; or __fish_klicky_at help audio; or __fish_klicky_at audio help'
complete -c klicky -n $audio -a status -d 'Show confirmed audio state'
complete -c klicky -n $audio -a outputs -d 'List selectable outputs'
complete -c klicky -n $audio -a select -d 'Select an output by backend and ID'
complete -c klicky -n $audio -a follow-default -d 'Follow the system default output'
complete -c klicky -n $audio -a retry -d 'Retry audio recovery'
complete -c klicky -n $audio -a help -d 'Show audio command help'

set -l service '__fish_klicky_at service; or __fish_klicky_at help service; or __fish_klicky_at service help'
complete -c klicky -n $service -a autostart -d 'Change login startup only'
complete -c klicky -n $service -a enable -d 'Start at login and start now'
complete -c klicky -n $service -a disable -d 'Stop now and disable login startup'
complete -c klicky -n $service -a start -d 'Start the installed service'
complete -c klicky -n $service -a stop -d 'Stop the installed service'
complete -c klicky -n $service -a status -d 'Show startup and service state'
complete -c klicky -n $service -a help -d 'Show service command help'

set -l autostart '__fish_klicky_at service autostart; or __fish_klicky_at help service autostart; or __fish_klicky_at service help autostart; or __fish_klicky_at service autostart help'
complete -c klicky -n $autostart -a 'enable disable' -d 'Change login startup only'
complete -c klicky -n $autostart -a help -d 'Show autostart command help'

complete -c klicky -n '__fish_klicky_using start' -l benchmark -d 'Print keypress latency measurements'
complete -c klicky -n '__fish_klicky_using status' -l json -d 'Print structured status'
complete -c klicky -n '__fish_klicky_using update' -l check -d 'Check without opening an update route'
complete -c klicky -n '__fish_klicky_using update; and contains -- --check (commandline -opc); and not contains -- --yes (commandline -opc)' -l json -d 'Print structured update check'
complete -c klicky -n '__fish_klicky_using update; and not contains -- --json (commandline -opc)' -l yes -d 'Accept the update handoff without prompting'
# Handle separate values explicitly instead of Fish's flag-shaped-ID heuristic.
# Determine the platform once when loading, without querying audio devices.
set -l unix_backends
switch (uname -s)
    case Linux
        set unix_backends pulse-audio
    case Darwin
        set unix_backends core-audio
end
complete -c klicky -n __fish_klicky_select_option -l backend -a "$unix_backends" -d 'Unix audio backend'
complete -c klicky -n '__fish_klicky_expects --backend' -a "$unix_backends" -d 'Unix audio backend'
complete -c klicky -n __fish_klicky_select_option -l id -d 'Opaque output ID from audio outputs'
