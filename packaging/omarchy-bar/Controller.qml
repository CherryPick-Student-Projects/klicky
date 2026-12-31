import QtQuick
import Quickshell.Io
import "Audio.mjs" as Audio
import "Update.mjs" as Update

Item {
  id: root

  property string executable: "klicky"
  property bool panelOpen: false
  property bool known: false
  property bool running: false
  property bool paused: false
  property bool autostart: false
  property real volume: 0
  property string soundPack: ""
  property var packs: []
  property string error: ""
  property string actionError: ""
  property bool checkingUpdates: false
  property string updateResult: ""
  property string updateError: ""
  property string updateExecutable: ""
  property bool updateOverflow: false
  property bool updateInFlight: false
  property bool updateCancelling: false
  property bool updateLegacy: false
  property double updateDeadline: 0
  property bool actionInFlight: false
  property bool statusInFlight: false
  property bool awaitingConfirmation: false
  property bool needsConfirmation: false
  property bool audioOutcomePending: false
  readonly property bool busy: actionInFlight
  readonly property bool canEdit: known && !needsConfirmation
  property var pendingActions: []
  property var activeArgs: []
  signal statusAccepted()
  property int epoch: 0
  property int statusEpoch: 0
  property bool audioKnown: false
  property var audioState: null
  property var audioList: null
  property string audioError: ""
  property int audioEpoch: 0
  property string audioKind: "status"
  property bool audioOverflow: false
  property bool forceOutputs: true
  readonly property bool audioUnavailable: audioKnown && audioState.availability !== "available"

  onExecutableChanged: {
    epoch += 1
    pendingActions = []
    known = false
    clearAudio()
    updateResult = ""
    updateError = ""
    updateExecutable = ""
    checkingUpdates = false
    if (updateInFlight) {
      updateCancelling = true
      updateCheck.running = false
    }
    Qt.callLater(root.refresh)
  }
  onPanelOpenChanged: if (panelOpen) { forceOutputs = true; refresh() }

  function refresh(force) {
    if (force === true) { forceOutputs = true; actionError = "" }
    if (statusInFlight || busy) return
    statusEpoch = epoch
    statusInFlight = true
    status.command = bounded(["status", "--json"], "20s")
    status.running = true
  }

  function bounded(args, limit) {
    return ["timeout", "--kill-after=1s", limit, executable].concat(args)
  }

  function checkForUpdates() {
    if (checkingUpdates || updateInFlight) return false
    updateResult = ""
    updateError = ""
    updateOverflow = false
    updateCheck.output = ""
    updateCheck.diagnostic = ""
    updateExecutable = executable
    checkingUpdates = true
    updateLegacy = false
    updateDeadline = Date.now() + 25000
    updateInFlight = true
    updateCheck.command = bounded(["update", "--check", "--json"], "25s")
    updateCheck.running = true
    return true
  }

  function boundUpdateOutput(text) {
    if (updateCheck.running && !updateOverflow && text.length > 4096) {
      updateOverflow = true
      updateCheck.running = false
    }
  }

  function acceptUpdate(output, diagnostic, code) {
    if (updateExecutable !== executable) return
    if (!updateOverflow && output.length <= 4096 && diagnostic.length <= 4096
        && !updateLegacy && Update.unsupportedJson(diagnostic, code)) {
      const remaining = updateDeadline - Date.now()
      if (remaining > 0) {
        updateLegacy = true
        updateCheck.output = ""
        updateCheck.diagnostic = ""
        Qt.callLater(function() {
          if (!root.checkingUpdates || root.updateExecutable !== root.executable) return
          const seconds = (root.updateDeadline - Date.now()) / 1000
          if (seconds <= 0) {
            root.checkingUpdates = false
            root.updateError = "update.timeout"
            return
          }
          updateCheck.command = root.bounded(["update", "--check"], seconds.toFixed(3) + "s")
          root.updateInFlight = true
          updateCheck.running = true
        })
        return
      }
      checkingUpdates = false
      updateError = "update.timeout"
      return
    }
    checkingUpdates = false
    if (updateOverflow || output.length > 4096 || diagnostic.length > 4096) {
      updateError = "update.invalid"
    } else if (code === 124 || code === 137) {
      updateError = "update.timeout"
    } else if (code !== 0) {
      updateError = /unrecognized subcommand ['"]update['"]/i.test(diagnostic) ? "update.older" : "update.failed"
    } else {
      try { updateResult = Update.summary(output, updateLegacy) }
      catch (_) { updateError = "update.invalid" }
    }
  }

  function acceptStatus(text, code) {
    if (statusEpoch !== epoch || busy) return
    if (code !== 0) {
      known = false
      pendingActions = []
      clearAudio()
      error = "Cannot read Klicky status. Check that a compatible Klicky engine is installed."
      return
    }
    try {
      const value = JSON.parse(text)
      if (value.schema_version !== 1 || typeof value.running !== "boolean"
          || typeof value.process_exists !== "boolean" || typeof value.paused !== "boolean"
          || typeof value.autostart !== "boolean" || typeof value.volume !== "number"
          || !isFinite(value.volume) || value.volume < 0 || value.volume > 1
          || typeof value.sound_pack !== "string" || !Array.isArray(value.packs)
          || value.packs.some(function(pack) { return typeof pack !== "string" || !pack.length || pack.length > 256 })) {
        throw new Error("Unsupported status")
      }
      if (value.process_exists && !value.running) {
        known = false
        pendingActions = []
        clearAudio()
        error = "Klicky is starting or unresponsive. Refresh before changing playback."
        return
      }
      running = value.running
      paused = value.paused
      autostart = value.autostart
      volume = value.volume
      soundPack = value.sound_pack
      if (JSON.stringify(packs) !== JSON.stringify(value.packs)) packs = value.packs
      known = true
      awaitingConfirmation = false
      needsConfirmation = false
      activeArgs = []
      error = ""
      if (running) refreshAudio()
      else clearAudio()
      statusAccepted()
      if (pendingActions.length) Qt.callLater(root.runNextAction)
    } catch (_) {
      known = false
      pendingActions = []
      clearAudio()
      error = "Klicky Bar needs status --json schema 1. Update the Klicky engine."
    }
  }

  function execute(args) {
    if (!canEdit) return false
    if (busy || awaitingConfirmation || statusInFlight || pendingActions.length) {
      // Keep the newest edit for each setting without overlapping CLI actions.
      const key = args[0] === "pause" || args[0] === "resume" ? "pause-state"
          : args[0] === "audio" ? (args[1] === "select" || args[1] === "follow-default" ? "audio-output" : "audio:" + args[1])
          : args[0] === "service" ? args.slice(0, 2).join(":") : args[0]
      const queued = pendingActions.filter(function(item) { return item.key !== key })
      if (queued.length >= 8) {
        actionError = "Too many pending changes. Wait for Klicky to finish."
        return false
      }
      pendingActions = queued.concat([{key: key, args: args.slice()}])
      Qt.callLater(root.runNextAction)
      return true
    }
    startAction(args)
    return true
  }

  function runNextAction() {
    if (busy || awaitingConfirmation || statusInFlight || !canEdit || !pendingActions.length) return
    const next = pendingActions[0]
    pendingActions = pendingActions.slice(1)
    startAction(next.args)
  }

  function startAction(args) {
    actionInFlight = true
    awaitingConfirmation = true
    if (args[0] === "audio") audioOutcomePending = true
    epoch += 1
    if (audioQuery.running) audioQuery.running = false
    actionError = ""
    activeArgs = args.slice()
    action.command = bounded(args, "30s")
    action.running = true
  }

  function isPending(command) {
    return (busy || awaitingConfirmation) && activeArgs[0] === command
        || command === "audio" && audioOutcomePending
        || pendingActions.some(function(item) { return item.args[0] === command })
  }

  function clearAudio() {
    audioOutcomePending = false
    audioKnown = false
    audioState = null
    audioList = null
    audioError = ""
    forceOutputs = true
  }

  function refreshAudio() {
    if (!known || !running || busy || audioQuery.running) return
    audioEpoch = epoch
    audioKind = "status"
    audioOverflow = false
    audioQuery.command = bounded(["audio", "status"], "5s")
    audioQuery.running = true
  }

  function acceptAudio(text, code) {
    if (audioEpoch !== epoch || busy || !known || !running) return
    if (code !== 0 || audioOverflow) {
      audioOutcomePending = false
      if (audioKind === "status") { audioKnown = false; audioState = null }
      audioList = null
      audioError = "Audio controls could not refresh. Update the engine or try Refresh."
      return
    }
    try {
      if (audioKind === "status") {
        const next = Audio.status(text)
        const changed = !audioState || JSON.stringify(next) !== JSON.stringify(audioState)
        if (changed) audioState = next
        audioOutcomePending = false
        audioKnown = true
        audioError = ""
        if (next.can_enumerate && (forceOutputs || changed || !audioList)) {
          forceOutputs = false
          audioKind = "outputs"
          audioOverflow = false
          audioQuery.command = bounded(["audio", "outputs"], "5s")
          audioQuery.running = true
        } else if (!next.can_enumerate) audioList = null
      } else {
        const nextList = Audio.outputs(text)
        if (JSON.stringify(nextList) !== JSON.stringify(audioList)) audioList = nextList
        audioError = ""
      }
    } catch (_) {
      audioOutcomePending = false
      if (audioKind === "status") { audioKnown = false; audioState = null }
      audioList = null
      audioError = "Audio controls need a compatible engine and valid audio status."
    }
  }

  function chooseAudio(value) {
    if (!known || !running || !audioKnown) return false
    const args = Audio.command(value, audioState, audioList)
    return args !== null && execute(args)
  }

  function retryAudio() {
    return known && running && audioKnown && audioState.can_retry && execute(["audio", "retry"])
  }

  function boundAudioOutput(text) {
    if (audioQuery.running && !audioOverflow && Audio.bytes(text) > 32768) {
      audioOverflow = true
      // Terminate timeout, which forwards termination to its child. Its
      // kill-after deadline bounds a CLI that ignores termination.
      audioQuery.running = false
    }
  }

  Component.onCompleted: refresh()
  Timer {
    interval: root.panelOpen ? 2000 : 10000
    running: true
    repeat: true
    onTriggered: root.refresh()
  }
  Timer { id: afterAction; interval: 50; onTriggered: root.refresh() }
  Process {
    id: updateCheck
    // A streaming collector can retain its previous text when a stream is silent.
    property string output: ""
    property string diagnostic: ""
    stdout: StdioCollector {
      waitForEnd: false
      onTextChanged: {
        updateCheck.output = text
        root.boundUpdateOutput(text)
      }
    }
    stderr: StdioCollector {
      waitForEnd: false
      onTextChanged: {
        updateCheck.diagnostic = text
        root.boundUpdateOutput(text)
      }
    }
    onExited: function(code) {
      root.updateInFlight = false
      if (root.updateCancelling) {
        root.updateCancelling = false
        return
      }
      root.acceptUpdate(output, diagnostic, code)
    }
  }
  Process {
    id: audioQuery
    stdout: StdioCollector { id: audioOutput; waitForEnd: false; onTextChanged: root.boundAudioOutput(text) }
    stderr: StdioCollector { waitForEnd: false; onTextChanged: root.boundAudioOutput(text) }
    onExited: function(code) {
      root.acceptAudio(audioOutput.text, code)
      if (root.audioEpoch !== root.epoch) Qt.callLater(root.refreshAudio)
    }
  }
  Process {
    id: status
    stdout: StdioCollector { id: statusOutput }
    stderr: StdioCollector {}
    onExited: function(code) {
      root.statusInFlight = false
      root.acceptStatus(statusOutput.text, code)
      if (root.statusEpoch !== root.epoch) afterAction.restart()
    }
  }
  Process {
    id: action
    stdout: StdioCollector {}
    stderr: StdioCollector {}
    onExited: function(code) {
      if (code !== 0) {
        root.needsConfirmation = true
        root.pendingActions = []
        root.actionError = "The command failed or timed out. Refresh to check Klicky before retrying."
      }
      root.actionInFlight = false
      afterAction.restart()
    }
  }
}
