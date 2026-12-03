import QtQuick
import Quickshell
import "./controller" as Klicky

Item {
  id: root
  property int phase: 0
  property int healthLosses: 0
  property bool tracking: false
  property bool failed: false
  property bool rejectedUncheckedAction: false
  property bool heldPackUntilConfirmation: false
  property var initialPacks: null
  property var initialAudio: null
  readonly property string valid: JSON.stringify({schema_version: 1, running: true, process_exists: true, paused: false, autostart: true, volume: 0.1, sound_pack: "eg-oreo", packs: ["eg-oreo", "eg-crystal-purple"]})

  function check(condition, message) {
    if (condition) return true
    failed = true
    console.error("KLICKY-TEST-FAIL: " + message)
    Qt.quit()
    return false
  }

  Klicky.Controller { id: controller; executable: Quickshell.env("KLICKY_TEST_CLI") }
  Klicky.VolumeDraft { id: volumeDraft; engine: controller }
  Connections {
    target: controller
    function onKnownChanged() { if (root.tracking && !controller.known) root.healthLosses += 1 }
    function onActionErrorChanged() {
      if (root.phase === 2 && controller.actionError.length) root.rejectedUncheckedAction = !controller.execute(["volume", "0.4"])
    }
    function onBusyChanged() {
      if (!controller.busy && controller.activeArgs[0] === "switch") root.heldPackUntilConfirmation = controller.isPending("switch")
    }
  }
  Timer {
    interval: 20; running: true; repeat: true
    onTriggered: {
      if (root.failed) return
      if (root.phase === 0 && controller.known && controller.audioKnown && controller.audioList) {
        root.tracking = true
        root.initialPacks = controller.packs
        root.initialAudio = controller.audioState
        controller.acceptStatus(root.valid, 0)
        if (!root.check(root.healthLosses === 0, "unchanged polling invalidated known state")) return
        if (!root.check(controller.packs === root.initialPacks && controller.audioState === root.initialAudio, "unchanged polling replaced displayed models")) return
        controller.execute(["volume", "0.2"])
        controller.execute(["volume", "0.21"])
        controller.execute(["volume", "0.22"])
        controller.execute(["volume", "0.25"])
        controller.execute(["switch", "--", "eg-crystal-purple"])
        if (!root.check(controller.known && controller.audioKnown && controller.audioState === root.initialAudio, "an action cleared confirmed display state")) return
        root.phase = 1
      } else if (root.phase === 1 && !controller.busy && !controller.pendingActions.length && controller.volume === 0.25 && controller.soundPack === "eg-crystal-purple") {
        if (!root.check(root.healthLosses === 0, "a successful action invalidated known state")) return
        if (!root.check(root.heldPackUntilConfirmation, "pack binding released before confirming status")) return
        controller.execute(["volume", "0.3"])
        controller.execute(["switch", "--", "eg-oreo"])
        root.phase = 2
      } else if (root.phase === 2 && !controller.busy && !controller.awaitingConfirmation && controller.actionError.length && !controller.pendingActions.length) {
        if (!root.check(root.rejectedUncheckedAction, "failed action allowed an unchecked edit")) return
        if (!root.check(controller.known && controller.volume === 0.25 && controller.soundPack === "eg-crystal-purple", "failed command published an unconfirmed value")) return
        // A sent draft is a preview only. Recovery must show the newer live value.
        volumeDraft.editing = true
        volumeDraft.unsent = false
        volumeDraft.draft = 0.3
        controller.statusEpoch = controller.epoch
        controller.acceptStatus("invalid JSON", 0)
        if (!root.check(!controller.known && !controller.audioKnown, "malformed status left unsafe actions available")) return
        controller.statusEpoch = controller.epoch - 1
        controller.acceptStatus(root.valid, 0)
        if (!root.check(!controller.known, "stale status restored health")) return
        controller.statusEpoch = controller.epoch
        const recovered = JSON.parse(root.valid)
        recovered.volume = 0.6
        controller.acceptStatus(JSON.stringify(recovered), 0)
        if (!root.check(!volumeDraft.editing && !volumeDraft.unsent && controller.volume === 0.6, "recovery retained an already-sent draft")) return
        console.log("KLICKY-TEST-PASS")
        Qt.quit()
      }
    }
  }
  Timer { interval: 15000; running: true; onTriggered: root.check(false, "controller test timed out: " + JSON.stringify({phase: root.phase, known: controller.known, audio: controller.audioKnown, error: controller.error, actionError: controller.actionError, volume: controller.volume, pack: controller.soundPack, pending: controller.pendingActions, busy: controller.busy})) }
}
