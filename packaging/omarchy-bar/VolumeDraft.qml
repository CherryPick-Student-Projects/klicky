import QtQuick

QtObject {
  id: root
  required property var engine
  property bool pressed: false
  property bool editing: false
  property bool unsent: false
  property real draft: 0

  function move(value) {
    draft = value
    editing = true
    unsent = true
    commit.restart()
  }

  function confirm() {
    if (unsent) {
      if (!pressed && !commit.running && engine.canEdit) commit.restart()
    } else if (!pressed && !engine.isPending("volume")) {
      editing = false
    }
  }

  onPressedChanged: if (!pressed && unsent) commit.restart()
  onEngineChanged: { if (commit) commit.stop(); editing = false; unsent = false }

  property Timer commit: Timer {
    interval: 250
    onTriggered: {
      if (root.pressed) restart()
      else if (root.unsent && root.engine.execute(["volume", root.draft.toFixed(2)])) root.unsent = false
    }
  }
  property Connections confirmation: Connections {
    target: root.engine
    function onStatusAccepted() { root.confirm() }
  }
}
