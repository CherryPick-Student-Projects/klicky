import QtQuick
import Quickshell
import "./controller" as Klicky

Item {
  id: root
  property int attempt: -1
  property int refreshes: 0
  property int refreshesBeforeStall: 0
  property bool failed: false
  readonly property var expectedErrors: ["", "update.failed", "update.invalid", "update.timeout", "",
                                         "update.older", "update.invalid", "update.invalid", ""]

  function check(condition, message) {
    if (condition) return true
    failed = true
    console.error("KLICKY-UPDATE-FAIL: " + message)
    Qt.quit()
    return false
  }

  function startNext() {
    attempt += 1
    if (attempt === expectedErrors.length) {
      console.log("KLICKY-UPDATE-PASS")
      Qt.quit()
      return
    }
    if (expectedErrors[attempt] === "update.timeout") refreshesBeforeStall = refreshes
    if (!check(controller.checkForUpdates() && controller.checkingUpdates, "check did not start")) return
    check(!controller.checkForUpdates(), "a duplicate click was accepted")
  }

  Klicky.Controller {
    id: controller
    executable: Quickshell.env("KLICKY_TEST_CLI")
    panelOpen: true
    onStatusAccepted: root.refreshes += 1
  }

  Timer {
    interval: 30
    running: true
    repeat: true
    onTriggered: {
      if (root.failed || controller.checkingUpdates || !controller.known) return
      if (root.attempt >= 0) {
        if (!root.check(controller.paused && controller.running && controller.autostart
                       && controller.volume === 0.1 && controller.soundPack === "eg-oreo",
                       "checking changed playback")) return
        if (!root.check(controller.updateError === root.expectedErrors[root.attempt],
                       "unexpected result for attempt " + root.attempt + ": " + controller.updateError)) return
        if (!root.expectedErrors[root.attempt]) {
          const version = root.attempt === 4 ? "0.9.0" : "0.8.0"
          if (!root.check(controller.updateResult.includes("Latest stable: " + version)
                         && controller.updateResult.includes("Installation: pacman")
                         && controller.updateResult.includes("Check pacman"), "summary or guidance missing")) return
        } else if (!root.check(!controller.updateResult, "failure displayed a stale summary")) return
        if (controller.updateError === "update.timeout" && !root.check(root.refreshes > root.refreshesBeforeStall,
                                                                      "status polling stopped during the update check")) return
      }
      root.startNext()
    }
  }
  Timer { interval: 40000; running: true; onTriggered: root.check(false, "fixture timed out") }
}
