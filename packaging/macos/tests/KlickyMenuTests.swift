func expectFailure(_ text: String, _ operation: () throws -> Void) {
    do { try operation(); fatalError("Expected failure: \(text)") }
    catch { precondition(error.localizedDescription.contains(text), error.localizedDescription) }
}

let client = CLIClient(binary: "/bin/sh", timeout: 0.4, outputLimit: 32768)
let success = try client.invoke(["-c", "printf '%s' \"$1\"", "fixture", "a pack with spaces; $(echo literal)"])
precondition(String(decoding: success, as: UTF8.self) == "a pack with spaces; $(echo literal)")
expectFailure("fixture diagnostic") { _ = try client.invoke(["-c", "printf 'fixture diagnostic' >&2; exit 2"]) }
expectFailure("too much output") { _ = try client.invoke(["-c", "yes diagnostic >&2"]) }
let started = ProcessInfo.processInfo.systemUptime
expectFailure("timed out") { _ = try client.invoke(["-c", "exec sleep 5"]) }
precondition(ProcessInfo.processInfo.systemUptime - started < 1.5)
do { _ = try CLIClient(binary: "/nonexistent/klicky").invoke([]); fatalError("Accepted a missing CLI") } catch {}
// An inherited pipe must not make us wait for EOF after the CLI exits.
let inheritedPipe = ProcessInfo.processInfo.systemUptime
let inheritedOutput = try client.invoke(["-c", "sleep 1 & printf done"])
precondition(String(decoding: inheritedOutput, as: UTF8.self) == "done")
precondition(ProcessInfo.processInfo.systemUptime - inheritedPipe < 0.8)
let valid = Data(#"{"schema_version":1,"running":true,"process_exists":true,"paused":true,"sound_pack":"pack","volume":0.73,"packs":["pack"],"autostart":false}"#.utf8)
let decoded = try PlaybackState.decode(valid)
precondition(decoded.paused && decoded.volume == 0.73)
expectFailure("invalid Klicky status") {
    _ = try PlaybackState.decode(Data(String(decoding: valid, as: UTF8.self).replacingOccurrences(of: "0.73", with: "1.5").utf8))
}
expectFailure("invalid Klicky status") {
    _ = try PlaybackState.decode(Data(String(decoding: valid, as: UTF8.self).replacingOccurrences(of: "\"schema_version\":1", with: "\"schema_version\":2").utf8))
}
do { _ = try PlaybackState.decode(Data("not json".utf8)); fatalError("Accepted malformed JSON") } catch {}
print("Menu client tests passed")


// Exercise real AppKit menu items and dispatch through the same action selector
// used by native clicks. This does not substitute for physical audio/VoiceOver QA.
extension KlickyMenu {
    func testNativeMenu() throws {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        defer { NSStatusBar.system.removeStatusItem(item) }
        menu.autoenablesItems = false
        item.menu = menu

        func entry(_ title: String, in parent: NSMenu? = nil) -> NSMenuItem {
            guard let result = (parent ?? menu).item(withTitle: title) else {
                fatalError("Missing menu item: \(title)")
            }
            return result
        }
        func load(running: Bool = true, paused: Bool = false, volume: Double = 0.73) {
            state = PlaybackState(schema_version: 1, running: running, process_exists: running,
                                  paused: paused, sound_pack: "--help", volume: volume,
                                  packs: ["--help", "-custom"], autostart: true)
            render()
        }
        for appearance in [NSAppearance.Name.aqua, .darkAqua] {
            NSApplication.shared.appearance = NSAppearance(named: appearance)
            load()
            precondition(entry("Pause").isEnabled && !entry("Resume").isEnabled)
            precondition(entry("Start Klicky at Login").state == .on)
            precondition(!entry("Start Klicky").isEnabled && entry("Stop Klicky").isEnabled)
            let volume = entry("Volume").submenu!
            precondition(entry("73%", in: volume).state == .on)
            let packs = entry("Sound Pack").submenu!
            precondition(entry("--help", in: packs).state == .on)
            for pack in ["--help", "-custom"] {
                precondition(entry(pack, in: packs).representedObject as? [String] == ["switch", "--", pack])
            }
            load(paused: true)
            precondition(!entry("Pause").isEnabled && entry("Resume").isEnabled)
            load(volume: 0)
            precondition(entry("0% (Mute)", in: entry("Volume").submenu!).state == .on)
            precondition(entry("Pause").isEnabled && !entry("Resume").isEnabled)
            load(running: false)
            precondition(!entry("Pause").isEnabled && !entry("Resume").isEnabled)
            precondition(entry("Start Klicky").isEnabled && !entry("Stop Klicky").isEnabled)
            lastActionError = "fixture action failed"
            render()
            precondition(entry("Error: fixture action failed").toolTip == "fixture action failed")
            actionInFlight = true
            render()
            precondition(!entry("Refresh Status").isEnabled && entry("Quit Menu Bar App").isEnabled)
            actionInFlight = false
            lastActionError = nil
        }
        load()
        let packMenu = entry("Sound Pack").submenu!
        packMenu.performActionForItem(at: packMenu.index(of: entry("--help", in: packMenu)))
        let deadline = ProcessInfo.processInfo.systemUptime + 5
        while busy && ProcessInfo.processInfo.systemUptime < deadline {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        precondition(!busy && visibleError == nil, "Native menu action did not finish successfully")
        let unavailableAudio = entry("Audio Output").submenu!
        precondition(entry("Audio controls unavailable", in: unavailableAudio).isEnabled == false)
        precondition(entry("Resume").isEnabled && entry("Stop Klicky").isEnabled)
    }

    func testStatusErrorRecovery(statusFile: URL, validStatus: Data) throws {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        defer { NSStatusBar.system.removeStatusItem(item) }
        menu.autoenablesItems = false
        item.menu = menu

        func settle() {
            let deadline = ProcessInfo.processInfo.systemUptime + 5
            while busy && ProcessInfo.processInfo.systemUptime < deadline {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
            }
            precondition(!busy, "Status refresh did not finish")
        }
        func poll() {
            refresh()
            settle()
        }
        func click(_ title: String) {
            let entry = menu.item(withTitle: title)!
            precondition(entry.isEnabled)
            menu.performActionForItem(at: menu.index(of: entry))
            settle()
        }
        func errorItem() -> NSMenuItem? {
            menu.items.first { $0.title.hasPrefix("Error: ") }
        }

        let invalidStatus = Data("invalid status JSON".utf8)
        try invalidStatus.write(to: statusFile)
        poll()
        precondition(menu.item(withTitle: "Klicky is Unavailable") != nil)
        precondition(errorItem() != nil)

        try validStatus.write(to: statusFile)
        poll()
        precondition(menu.item(withTitle: "Klicky is Paused") != nil)
        precondition(errorItem() == nil, "Successful polling kept a stale status error")

        click("Resume")
        precondition(errorItem()?.title == "Error: Fixture resume failed")
        try invalidStatus.write(to: statusFile)
        poll()
        try validStatus.write(to: statusFile)
        poll()
        precondition(errorItem()?.title == "Error: Fixture resume failed", "Polling replaced an explicit action error")

        click("Refresh Status")
        precondition(errorItem() == nil, "Manual refresh kept an old action error")
        click("Resume")
        click("Stop Klicky")
        precondition(errorItem() == nil, "A successful action kept an old action error")
    }

    func testAudioMenu(mode: URL, arguments: URL, queries: URL) throws {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        defer { NSStatusBar.system.removeStatusItem(item) }
        menu.autoenablesItems = false
        item.menu = menu

        func settle() {
            let deadline = ProcessInfo.processInfo.systemUptime + 5
            while busy && ProcessInfo.processInfo.systemUptime < deadline {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
            }
            precondition(!busy, "Audio menu did not finish its pending work")
        }
        func outputMenu() -> NSMenu { menu.item(withTitle: "Audio Output")!.submenu! }
        func click(_ entry: NSMenuItem) {
            let parent = entry.menu!
            precondition(entry.isEnabled)
            parent.performActionForItem(at: parent.index(of: entry))
            settle()
        }
        func choices() -> [NSMenuItem] {
            outputMenu().items.filter {
                let args = $0.representedObject as? [String]
                return args?.first == "audio" && args?.dropFirst().first == "select"
            }
        }

        try "working".write(to: mode, atomically: true, encoding: .utf8)
        request(nil, refreshOutputs: true)
        settle()
        let duplicateChoices = choices()
        precondition(duplicateChoices.count == 2)
        precondition(duplicateChoices[0].title != duplicateChoices[1].title)
        let missing = outputMenu().item(withTitle: "missing-device (Unavailable)")!
        precondition(missing.state == .on && !missing.isEnabled)
        click(duplicateChoices[1])
        let selection = try String(contentsOf: arguments, encoding: .utf8)
        precondition(selection == "audio\nselect\n--backend\ncore-audio\n--id\nsecond device\n")
        precondition(choices()[1].state == .on && choices()[0].state == .off)
        click(outputMenu().item(withTitle: "Retry Audio")!)
        let retry = try String(contentsOf: arguments, encoding: .utf8)
        precondition(retry == "audio\nretry\n")
        precondition(state?.paused == true && audio?.manual_paused == true)

        try "".write(to: queries, atomically: true, encoding: .utf8)
        request(nil, refreshOutputs: true)
        request(["audio", "retry"])
        request(["audio", "follow-default"])
        request(nil, refreshOutputs: true)
        request(nil, refreshOutputs: true)
        precondition(menu.item(withTitle: "Quit Menu Bar App")!.isEnabled)
        settle()
        let queuedAction = try String(contentsOf: arguments, encoding: .utf8)
        let refreshes = try String(contentsOf: queries, encoding: .utf8)
        precondition(queuedAction == "audio\nretry\n")
        precondition(refreshes == "outputs\noutputs\n")
        precondition(state?.paused == true && audio?.manual_paused == true)

        for failure in ["malformed", "oversized"] {
            try failure.write(to: mode, atomically: true, encoding: .utf8)
            click(outputMenu().item(withTitle: "Refresh Audio Outputs")!)
            precondition(choices().isEmpty)
            precondition(audioError != nil && outputMenu().items.contains { $0.title.hasPrefix("Error: ") })
            if failure == "oversized" { precondition(audioError?.contains("too much output") == true) }
            precondition(outputMenu().item(withTitle: "Retry Audio")!.isEnabled)
            precondition(menu.item(withTitle: "Resume")!.isEnabled && menu.item(withTitle: "Quit Menu Bar App")!.isEnabled)
        }
        try "working".write(to: mode, atomically: true, encoding: .utf8)
        click(outputMenu().item(withTitle: "Refresh Audio Outputs")!)
        precondition(audioError == nil && choices().count == 2)
    }

    func testUpdateCheck(mode: URL, queries: URL) throws {
        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        defer { NSStatusBar.system.removeStatusItem(item) }
        menu.autoenablesItems = false
        item.menu = menu
        state = PlaybackState(schema_version: 1, running: true, process_exists: true,
                              paused: true, sound_pack: "pack", volume: 0.73,
                              packs: ["pack"], autostart: false)
        updateClient.timeout = 0.4
        render()

        func settle() {
            let deadline = ProcessInfo.processInfo.systemUptime + 3
            while updateCheckInFlight && ProcessInfo.processInfo.systemUptime < deadline {
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
            }
            precondition(!updateCheckInFlight, "Update check did not finish")
            precondition(state?.paused == true && menu.item(withTitle: "Resume")!.isEnabled)
        }
        func check(_ setting: String) throws {
            try setting.write(to: mode, atomically: true, encoding: .utf8)
            let action = menu.item(withTitle: "Check for updates")!
            precondition(action.isEnabled)
            menu.performActionForItem(at: menu.index(of: action))
            precondition(updateCheckInFlight && menu.item(withTitle: "Checking for updates…") != nil)
            precondition(!menu.item(withTitle: "Check for updates")!.isEnabled)
            settle()
        }

        try check("current")
        precondition(updateResult?.contains("Installed: 0.8.0") == true)
        precondition(updateResult?.contains("Latest stable: 0.8.0") == true)
        precondition(menu.item(withTitle: "Installation: Homebrew") != nil)
        try check("newer")
        precondition(updateResult?.contains("Latest stable: 0.9.0") == true)
        precondition(menu.item(withTitle: "A newer stable release is available.") != nil)
        let guidance = "Stop Klicky, run brew update and brew upgrade muneer320/tap/klicky, then restore playback."
        let wrapped = updateMenuLines(guidance)
        precondition(wrapped.count > 1 && wrapped.allSatisfy { $0.count <= 72 })
        precondition(wrapped.joined(separator: " ") == guidance)
        precondition(wrapped.allSatisfy { menu.item(withTitle: $0) != nil })
        request(nil)
        let statusDeadline = ProcessInfo.processInfo.systemUptime + 3
        while busy && ProcessInfo.processInfo.systemUptime < statusDeadline {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        precondition(!busy && updateResult?.contains("Latest stable: 0.9.0") == true)
        try check("offline")
        precondition(updateError?.contains("Could not reach GitHub") == true && updateResult == nil)
        try check("legacy")
        precondition(updateError?.contains("Upgrade the CLI and menu helper together") == true)
        try check("stall")
        precondition(updateError?.contains("timed out") == true)
        precondition(updateError?.contains("Select Check for updates again") == true)
        try check("current")
        precondition(updateError == nil && updateResult?.contains("Installed: 0.8.0") == true)

        try "".write(to: queries, atomically: true, encoding: .utf8)
        // Hold the update until refresh completes. Deadlines only guard against hangs.
        updateClient.timeout = 8
        try "hold".write(to: mode, atomically: true, encoding: .utf8)
        checkForUpdates()
        let startDeadline = ProcessInfo.processInfo.systemUptime + 3
        while try Data(contentsOf: queries).isEmpty {
            precondition(ProcessInfo.processInfo.systemUptime < startDeadline, "Update did not start")
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        checkForUpdates()
        precondition(updateCheckInFlight)
        request(nil)
        let refreshDeadline = ProcessInfo.processInfo.systemUptime + 3
        while busy && ProcessInfo.processInfo.systemUptime < refreshDeadline {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        precondition(!busy && updateCheckInFlight, "Status refresh waited for a stalled update check")
        try "current".write(to: mode, atomically: true, encoding: .utf8)
        settle()
        precondition(updateError == nil && updateResult?.contains("Installed: 0.8.0") == true)
        let calls = try String(contentsOf: queries, encoding: .utf8)
        precondition(calls == "update\n", "Repeated clicks ran more than one update check")
        precondition(menu.item(withTitle: "Quit Menu Bar App")!.isEnabled)
    }
}

let fixtureDirectory = FileManager.default.temporaryDirectory.appendingPathComponent("klicky-native-menu-" + UUID().uuidString)
try FileManager.default.createDirectory(at: fixtureDirectory, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: fixtureDirectory) }
let fixture = fixtureDirectory.appendingPathComponent("klicky")
let argumentsFile = fixtureDirectory.appendingPathComponent("arguments")
let statusFile = fixtureDirectory.appendingPathComponent("status.json")
let modeFile = fixtureDirectory.appendingPathComponent("mode")
let queriesFile = fixtureDirectory.appendingPathComponent("queries")
let audioStateFile = fixtureDirectory.appendingPathComponent("audio.json")
let outputListFile = fixtureDirectory.appendingPathComponent("outputs.json")
let updateModeFile = fixtureDirectory.appendingPathComponent("update-mode")
let updateQueriesFile = fixtureDirectory.appendingPathComponent("update-queries")
try valid.write(to: statusFile)
try Data(#"{"schema_version":1,"requested":{"mode":"device","backend":"core_audio","id":"missing-device"},"active":null,"availability":"unavailable","manual_paused":true,"can_select":true,"can_enumerate":true,"can_retry":true}"#.utf8).write(to: audioStateFile)
try Data(#"{"schema_version":1,"devices":[{"backend":"core_audio","id":"first","name":"Speakers"},{"backend":"core_audio","id":"second device","name":"Speakers"}],"default_id":"first"}"#.utf8).write(to: outputListFile)
let script = """
#!/bin/sh
if [ "$1" = status ]; then
    /bin/cat "\(statusFile.path)"
elif [ "$1" = resume ]; then
    printf '%s\\n' 'Fixture resume failed' >&2
    exit 1
elif [ "$1" = update ]; then
    printf '%s\\n' update >> "\(updateQueriesFile.path)"
    mode=$(/bin/cat "\(updateModeFile.path)")
    remaining=160
    while [ "$mode" = hold ]; do
        [ "$remaining" -gt 0 ] || exit 1
        remaining=$((remaining - 1))
        /bin/sleep 0.05
        mode=$(/bin/cat "\(updateModeFile.path)")
    done
    case "$mode" in
        current)
            printf '%s\\n' 'Installed: 0.8.0' 'Latest stable: 0.8.0' 'Installation: Homebrew' 'This build is at or ahead of the latest stable release.' 'Stop Klicky, run brew update and brew upgrade muneer320/tap/klicky, then restore playback.' ;;
        newer)
            printf '%s\\n' 'Installed: 0.8.0' 'Latest stable: 0.9.0' 'Installation: Homebrew' 'A newer stable release is available.' 'Stop Klicky, run brew update and brew upgrade muneer320/tap/klicky, then restore playback.' ;;
        offline) printf '%s\\n' 'Could not reach GitHub' >&2; exit 1 ;;
        legacy) printf '%s\\n' "error: unrecognized subcommand 'update'" >&2; exit 2 ;;
        stall) exec sleep 5 ;;
    esac
elif [ "$1" = audio ]; then
    if [ ! -f "\(modeFile.path)" ]; then
        printf '%s\\n' 'Audio controls are unavailable in this legacy CLI fixture.' >&2
        exit 2
    fi
    case "$2" in
        status) /bin/cat "\(audioStateFile.path)" ;;
        outputs)
            printf '%s\\n' outputs >> "\(queriesFile.path)"
            case "$(/bin/cat "\(modeFile.path)")" in
                malformed) printf '%s\\n' 'not json' ;;
                oversized) /usr/bin/head -c 40000 /dev/zero ;;
                *) /bin/cat "\(outputListFile.path)" ;;
            esac ;;
        select)
            printf '%s\\n' "$@" > "\(argumentsFile.path)"
            /usr/bin/sed -i '' 's/missing-device/second device/' "\(audioStateFile.path)" ;;
        *) printf '%s\\n' "$@" > "\(argumentsFile.path)" ;;
    esac
else
    printf '%s\\n' "$@" > "\(argumentsFile.path)"
fi
"""
try script.write(to: fixture, atomically: true, encoding: .utf8)
try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: fixture.path)
let oldCLI = ProcessInfo.processInfo.environment["KLICKY_MENU_CLI"]
setenv("KLICKY_MENU_CLI", fixture.path, 1)
defer {
    if let oldCLI = oldCLI { setenv("KLICKY_MENU_CLI", oldCLI, 1) }
    else { unsetenv("KLICKY_MENU_CLI") }
}
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let nativeMenu = KlickyMenu()
try nativeMenu.testNativeMenu()
let recordedArguments = try String(contentsOf: argumentsFile, encoding: .utf8)
precondition(recordedArguments == "switch\n--\n--help\n")
print("Native AppKit menu checks passed in Aqua and Dark Aqua; option-like pack action dispatched correctly")
try nativeMenu.testAudioMenu(mode: modeFile, arguments: argumentsFile, queries: queriesFile)
print("Native AppKit audio checks passed for selection, Pause, refresh coalescing and output errors")
try nativeMenu.testUpdateCheck(mode: updateModeFile, queries: updateQueriesFile)
print("Native AppKit update checks passed for current, newer, offline, legacy, timeout and duplicate clicks")
let statusMenu = KlickyMenu()
try statusMenu.testStatusErrorRecovery(statusFile: statusFile, validStatus: valid)
print("Native AppKit status checks passed for poll recovery and action error retention")
