import QtQuick
import QtQuick.Window
import QtQuick.Controls
import QtQuick.Layouts
import qs.Ui as Ui
import qs.Commons as Commons
import "Audio.mjs" as Audio

Ui.Panel {
  id: root
  moduleName: "io.github.muneer320.klicky-bar"
  manageIpc: false
  property var anchorItem: null
  property var hostWidget: null
  required property var engine
  readonly property bool volumeEditing: volumeEdit.editing
  property bool placementExpanded: false
  readonly property bool needsPlacement: !!hostWidget && !hostWidget.placementChosen
  readonly property bool moving: !!hostWidget && hostWidget.placementBusy
  readonly property bool canMove: !!hostWidget && !moving && !engine.busy && !volumeEditing
  readonly property color foreground: Commons.Color.popups.text
  readonly property color muted: Qt.darker(foreground, 1.45)
  readonly property string stateLabel: strings.t(!engine.known ? "status.unavailable" : !engine.running ? "status.stopped" : engine.paused ? "status.paused" : engine.audioUnavailable ? "status.audio-unavailable" : "status.ready")
  readonly property bool canChooseAudio: engine.canEdit && engine.running && engine.audioKnown && !!engine.audioState.requested && engine.audioState.can_select
  property var audioOptions: []
  readonly property string defaultAudioLabel: strings.t("audio.follow")
  onDefaultAudioLabelChanged: updateAudioOptions()

  function updateAudioOptions() {
    if (!engine || audioSelect.popupOpen) return
    const next = Audio.options(engine.audioState, engine.audioList, defaultAudioLabel)
    if (JSON.stringify(next) !== JSON.stringify(audioOptions)) audioOptions = next
  }
  readonly property string audioValue: {
    const value = Audio.selection(engine.audioState)
    return audioOptions.some(function(option) { return option.value === value }) ? value : strings.t("audio.choose")
  }
  readonly property string audioLabel: {
    const state = engine.audioState
    if (!state || !state.requested) return ""
    if (state.active) return state.active.name || state.active.id
    if (state.requested.mode === "system_default") return strings.t("audio.follow")
    const devices = engine.audioList ? engine.audioList.devices : []
    const match = devices.filter(function(device) { return device.id === state.requested.id })
    return match.length ? match[0].name || match[0].id : state.requested.id
  }
  readonly property string currentPlacement: {
    const layout = bar && bar.shell ? bar.shell.barConfig.layout || {} : {}
    const sections = { "left": "left", "right": "right", "centerBegin": "clock-left", "centerEnd": "clock-right" }
    for (const section in sections) {
      if ((layout[section] || []).some(function(entry) { return entry.id === root.moduleName })) return sections[section]
    }
    return ""
  }

  Commons.Translations { id: strings; directory: Qt.resolvedUrl("i18n") }

  Component.onCompleted: updateAudioOptions()

  function reveal(control, feedback) {
    if (!control || !control.activeFocus || packSelect.popupOpen || audioSelect.popupOpen) return
    const point = control.mapToItem(layout, 0, 0)
    const viewport = scroll.contentItem as Flickable
    if (!viewport) return
    const bottom = feedback && feedback.visible
        ? feedback.mapToItem(layout, 0, feedback.height).y : point.y + control.height
    if (point.y < viewport.contentY) viewport.contentY = point.y
    else if (bottom > viewport.contentY + scroll.availableHeight)
      viewport.contentY = Math.min(point.y, bottom - scroll.availableHeight)
  }
  function packLabel(name) {
    if (name === "eg-oreo") return "Oreo"
    if (name === "eg-crystal-purple") return "Crystal Purple"
    const match = /^cherrymx-(black|blue|brown|red)-(abs|pbt)$/.exec(name)
    return match ? "Cherry MX " + match[1][0].toUpperCase() + match[1].slice(1) + " · " + match[2].toUpperCase() : name
  }
  Connections {
    target: root.engine
    function onAudioStateChanged() { root.updateAudioOptions() }
    function onAudioListChanged() { root.updateAudioOptions() }
  }
  VolumeDraft { id: volumeEdit; engine: root.engine; pressed: volume.pressed }

  Ui.KeyboardPanel {
    id: popup
    anchorItem: root.anchorItem
    owner: root.hostWidget
    bar: root.bar
    open: root.opened
    focusTarget: panelContent
    contentWidth: popup.fittedContentWidth(Commons.Style.space(380))
    contentHeight: popup.fittedContentHeight(layout.implicitHeight)
    FocusScope {
      id: panelContent
      anchors.fill: parent
      Keys.onEscapePressed: root.close()
      Connections {
        id: focusWatch
        target: panelContent.Window.window
        function onActiveFocusItemChanged() { root.reveal(focusWatch.target.activeFocusItem) }
      }
      ScrollView {
        id: scroll
        objectName: "klickyControlsScroll"
        anchors.fill: parent
        clip: true
        contentWidth: availableWidth
        contentHeight: layout.implicitHeight
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        ColumnLayout {
          id: layout
          width: scroll.availableWidth
          spacing: Commons.Style.space(14)
          Ui.PanelHero {
            Layout.fillWidth: true
            title: "Klicky"
            meta: root.stateLabel
            foreground: root.foreground
            iconComponent: Component {
              Rectangle {
                implicitWidth: Commons.Style.space(44)
                implicitHeight: implicitWidth
                radius: Commons.Style.cornerRadius
                color: Qt.rgba(Commons.Color.accent.r, Commons.Color.accent.g, Commons.Color.accent.b, 0.12)
                KlickyIcon { anchors.centerIn: parent; width: Commons.Style.space(36); height: width; color: Commons.Color.accent }
              }
            }
            trailingControl: Component {
              Ui.Button {
                objectName: "klickyRefresh"
                text: "󰑐"
                tooltipText: strings.t("refresh")
                focusable: true; bordered: true
                enabled: !root.engine.busy
                Accessible.name: strings.t("refresh")
                onActiveFocusChanged: root.reveal(this)
                onClicked: root.engine.refresh(true)
              }
            }
          }
          PanelText { Layout.fillWidth: true; text: strings.t("subtitle"); color: root.muted; font.pixelSize: Commons.Style.font.caption }
          Rectangle {
            Layout.fillWidth: true
            implicitHeight: problem.implicitHeight + Commons.Style.space(20)
            radius: Commons.Style.cornerRadius
            visible: problem.text.length > 0
            color: Qt.rgba(Commons.Color.urgent.r, Commons.Color.urgent.g, Commons.Color.urgent.b, 0.12)
            PanelText {
              id: problem
              anchors.fill: parent; anchors.margins: Commons.Style.space(10)
              text: root.hostWidget && root.hostWidget.placementError || root.engine.error || root.engine.actionError
            }
          }
          ColumnLayout {
            Layout.fillWidth: true
            visible: root.needsPlacement || root.placementExpanded
            spacing: Commons.Style.space(8)
            PanelText { Layout.fillWidth: true; text: strings.t(root.needsPlacement ? "setup.title" : "placement.title"); font.bold: true; font.pixelSize: Commons.Style.font.subtitle }
            PanelText { Layout.fillWidth: true; text: strings.t("setup.detail"); color: root.muted; font.pixelSize: Commons.Style.font.caption }
            GridLayout {
              Layout.fillWidth: true
              columns: 2
              columnSpacing: Commons.Style.space(8); rowSpacing: Commons.Style.space(8)
              Repeater {
                model: ["left", "right", "clock-left", "clock-right"]
                delegate: Ui.Button {
                  required property string modelData
                  objectName: "klickyPlace-" + modelData
                  Layout.fillWidth: true
                  text: strings.t("placement." + (root.bar && root.bar.vertical ? "vertical." : "") + modelData)
                  iconText: root.bar && root.bar.vertical ? (modelData === "left" || modelData === "clock-left" ? "↑" : "↓") : (modelData === "left" || modelData === "clock-left" ? "←" : "→")
                  focusable: true; bordered: true
                  selected: root.currentPlacement === modelData
                  enabled: root.canMove
                  opacity: enabled ? 1 : 0.4
                  onActiveFocusChanged: root.reveal(this)
                  onClicked: root.hostWidget.choosePlacement(modelData)
                }
              }
            }
            Ui.PanelSeparator { Layout.fillWidth: true; Layout.topMargin: Commons.Style.space(6) }
          }
          RowLayout {
            Layout.fillWidth: true
            spacing: Commons.Style.space(8)
            Ui.Button {
              Layout.fillWidth: true
              text: strings.t("pause"); iconText: "󰏤"
              focusable: true; bordered: true
              selected: root.engine.known && root.engine.running && root.engine.paused
              enabled: root.engine.canEdit && root.engine.running && !root.engine.paused
              opacity: enabled ? 1 : 0.4
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.engine.execute(["pause"])
            }
            Ui.Button {
              Layout.fillWidth: true
              text: strings.t("resume"); iconText: "󰐊"
              focusable: true; bordered: true
              selected: root.engine.known && root.engine.running && !root.engine.paused
              enabled: root.engine.canEdit && root.engine.running && root.engine.paused
              opacity: enabled ? 1 : 0.4
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.engine.execute(["resume"])
            }
          }
          Ui.PanelSectionHeader { text: strings.t("sound.title") }
          Ui.Dropdown {
            id: packSelect
            Layout.fillWidth: true
            label: strings.t("sound.pack"); showLabel: false
            options: root.engine.packs.map(function(name) { return {value: name, label: root.packLabel(name)} })
            enabled: root.engine.canEdit
            opacity: enabled ? 1 : 0.4
            Accessible.name: strings.t("sound.pack")
            Binding { target: packSelect; property: "value"; value: root.engine.soundPack; when: root.engine.known && !root.engine.isPending("switch") && !packSelect.popupOpen }
            onChanged: function(value) { root.engine.execute(["switch", "--", value]) }
          }
          RowLayout {
            Layout.fillWidth: true
            PanelText { text: strings.t("volume.title"); color: root.muted }
            Item { Layout.fillWidth: true }
            PanelText { text: root.engine.known || root.volumeEditing ? Commons.I18n.formatNumber(Math.round(volume.value * 100)) + "%" : "…"; font.bold: true; font.pixelSize: Commons.Style.font.subtitle }
          }
          Slider {
            id: volume
            objectName: "klickyVolume"
            Layout.fillWidth: true
            from: 0; to: 1; stepSize: 0.01
            implicitHeight: Commons.Style.space(26)
            enabled: root.engine.canEdit
            opacity: enabled ? 1 : 0.4
            Accessible.name: strings.t("volume.title")
            onActiveFocusChanged: root.reveal(this)
            Binding { target: volume; property: "value"; value: root.engine.volume; when: !volume.pressed && !root.volumeEditing && root.engine.known && !root.engine.busy }
            onMoved: volumeEdit.move(value)
            background: Rectangle {
              x: volume.leftPadding
              y: volume.topPadding + (volume.availableHeight - height) / 2
              width: volume.availableWidth; height: Commons.Style.space(4)
              radius: height / 2
              color: Qt.rgba(root.foreground.r, root.foreground.g, root.foreground.b, 0.16)
              Rectangle {
                width: parent.width * volume.position; height: parent.height
                anchors.left: volume.mirrored ? undefined : parent.left
                anchors.right: volume.mirrored ? parent.right : undefined
                radius: height / 2
                color: Commons.Color.accent
              }
            }
            handle: Rectangle {
              x: volume.leftPadding + volume.visualPosition * (volume.availableWidth - width)
              y: volume.topPadding + (volume.availableHeight - height) / 2
              width: Commons.Style.space(16); height: width; radius: width / 2
              color: root.foreground
              border.width: volume.activeFocus ? Commons.Style.space(2) : 0
              border.color: Commons.Color.accent
            }
          }
          Ui.PanelSeparator { Layout.fillWidth: true }
          Ui.Toggle {
            Layout.fillWidth: true
            label: strings.t("startup.title"); description: strings.t("startup.detail")
            checked: root.engine.autostart
            enabled: root.engine.canEdit
            opacity: enabled ? 1 : 0.4
            onActiveFocusChanged: root.reveal(this)
            onClicked: root.engine.execute(["service", "autostart", checked ? "disable" : "enable"])
          }
          RowLayout {
            Layout.fillWidth: true
            Ui.Button {
              text: strings.t(root.engine.running ? "stop" : "start")
              focusable: true; bordered: true
              enabled: root.engine.canEdit
              opacity: enabled ? 1 : 0.4
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.engine.execute(["service", root.engine.running ? "stop" : "start"])
            }
            Item { Layout.fillWidth: true }
            Ui.Button {
              objectName: "klickyPlacement"
              text: strings.t("placement.title")
              focusable: true; enabled: root.canMove
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.placementExpanded = !root.placementExpanded
            }
          }
          Ui.PanelSectionHeader { text: strings.t("audio.title") }
          PanelText {
            Layout.fillWidth: true
            text: !root.engine.known || !root.engine.running ? strings.t("audio.start")
                : !root.engine.audioKnown ? strings.t("audio.unknown")
                : strings.t("audio.state." + root.engine.audioState.availability)
            color: root.muted
            font.pixelSize: Commons.Style.font.caption
          }
          PanelText {
            Layout.fillWidth: true
            visible: root.engine.audioKnown && !!root.engine.audioState.requested
            text: root.audioLabel
            color: root.muted
            font.pixelSize: Commons.Style.font.caption
          }
          Ui.Dropdown {
            id: audioSelect
            objectName: "klickyAudioOutput"
            Layout.fillWidth: true
            label: strings.t("audio.title"); showLabel: false
            options: root.audioOptions
            enabled: root.canChooseAudio
            opacity: enabled ? 1 : 0.4
            Accessible.name: strings.t("audio.title")
            Binding { target: audioSelect; property: "value"; value: root.audioValue; when: !audioSelect.popupOpen && !root.engine.isPending("audio") }
            onChanged: function(value) { root.engine.chooseAudio(value) }
            onPopupOpenChanged: if (!popupOpen) Qt.callLater(root.updateAudioOptions)
          }
          PanelText {
            Layout.fillWidth: true
            visible: root.engine.audioError.length > 0
            text: root.engine.audioError
            color: Commons.Color.urgent
            font.pixelSize: Commons.Style.font.caption
          }
          RowLayout {
            Layout.fillWidth: true
            Ui.Button {
              objectName: "klickyRetryAudio"
              text: strings.t("audio.retry")
              focusable: true; bordered: true
              enabled: root.engine.canEdit && root.engine.running && root.engine.audioKnown && root.engine.audioState.can_retry
              opacity: enabled ? 1 : 0.4
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.engine.retryAudio()
            }
            Ui.Button {
              objectName: "klickyRefreshAudio"
              text: strings.t("audio.refresh")
              focusable: true
              enabled: root.engine.canEdit && root.engine.running
              opacity: enabled ? 1 : 0.4
              onActiveFocusChanged: root.reveal(this)
              onClicked: root.engine.refresh(true)
            }
          }
          PanelText { Layout.fillWidth: true; text: strings.t("audio.detail"); color: root.muted; font.pixelSize: Commons.Style.font.caption }
          Ui.PanelSeparator { Layout.fillWidth: true }
          Ui.Button {
            id: checkUpdates
            objectName: "klickyCheckUpdates"
            text: strings.t("update.check")
            focusable: true; bordered: true
            Accessible.description: root.engine.checkingUpdates ? strings.t("update.checking") : ""
            onActiveFocusChanged: root.reveal(this, updateFeedback)
            onClicked: root.engine.checkForUpdates()
          }
          PanelText {
            id: updateFeedback
            Layout.fillWidth: true
            visible: text.length > 0
            text: root.engine.checkingUpdates ? strings.t("update.checking")
                : root.engine.updateError ? strings.t(root.engine.updateError)
                : root.engine.updateResult
            color: root.engine.updateError ? Commons.Color.urgent : root.foreground
            font.pixelSize: Commons.Style.font.caption
            onHeightChanged: Qt.callLater(root.reveal, checkUpdates, updateFeedback)
          }
        }
      }
    }
  }
}
