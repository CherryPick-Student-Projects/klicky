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
            lastError = "fixture action failed"
            render()
            precondition(entry("Error: fixture action failed").toolTip == "fixture action failed")
            actionInFlight = true
            render()
            precondition(!entry("Refresh Status").isEnabled && entry("Quit Menu Bar App").isEnabled)
            actionInFlight = false
            lastError = nil
        }
        load()
        let packMenu = entry("Sound Pack").submenu!
        packMenu.performActionForItem(at: packMenu.index(of: entry("--help", in: packMenu)))
        let deadline = ProcessInfo.processInfo.systemUptime + 5
        while busy && ProcessInfo.processInfo.systemUptime < deadline {
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.01))
        }
        precondition(!busy && lastError == nil, "Native menu action did not finish successfully")
        let unavailableAudio = entry("Audio Output").submenu!
        precondition(entry("Audio controls unavailable", in: unavailableAudio).isEnabled == false)
        precondition(entry("Resume").isEnabled && entry("Stop Klicky").isEnabled)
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
try valid.write(to: statusFile)
try Data(#"{"schema_version":1,"requested":{"mode":"device","backend":"core_audio","id":"missing-device"},"active":null,"availability":"unavailable","manual_paused":true,"can_select":true,"can_enumerate":true,"can_retry":true}"#.utf8).write(to: audioStateFile)
try Data(#"{"schema_version":1,"devices":[{"backend":"core_audio","id":"first","name":"Speakers"},{"backend":"core_audio","id":"second device","name":"Speakers"}],"default_id":"first"}"#.utf8).write(to: outputListFile)
let script = """
#!/bin/sh
if [ "$1" = status ]; then
    /bin/cat "\(statusFile.path)"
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
