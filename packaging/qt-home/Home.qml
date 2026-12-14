import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ApplicationWindow {
    id: window
    width: 800
    height: 600
    minimumWidth: 380
    minimumHeight: 420
    visible: true
    title: qsTr("Klicky Home")
    property bool lightAppearance: false
    property string previewPack: ""
    property string pendingPreviewEndpoint: ""
    readonly property var packs: [
        { id: "eg-oreo", name: qsTr("Oreo"), type: qsTr("Tactile"), code: "OR", tint: "#ccc0d8", note: qsTr("A rounded tap with a soft return.") },
        { id: "eg-crystal-purple", name: qsTr("Crystal Purple"), type: qsTr("Tactile"), code: "CP", tint: "#d3b6ed", note: qsTr("A brighter tap with a crisp release.") },
        { id: "cherrymx-red-pbt", name: qsTr("Cherry MX Red"), type: qsTr("Linear · PBT"), code: "RD", tint: "#f0a5ac", note: qsTr("A smooth press and a light bottom-out.") },
        { id: "cherrymx-brown-pbt", name: qsTr("Cherry MX Brown"), type: qsTr("Tactile · PBT"), code: "BR", tint: "#d7aa94", note: qsTr("A quiet bump with a rounded finish.") },
        { id: "cherrymx-blue-pbt", name: qsTr("Cherry MX Blue"), type: qsTr("Clicky · PBT"), code: "BL", tint: "#a6c6ee", note: qsTr("A clear click on the downstroke.") },
        { id: "cherrymx-black-pbt", name: qsTr("Cherry MX Black"), type: qsTr("Linear · PBT"), code: "BK", tint: "#ccc0d8", note: qsTr("A heavier linear sound.") },
        { id: "cherrymx-red-abs", name: qsTr("Cherry MX Red"), type: qsTr("Linear · ABS"), code: "RD", tint: "#f0a5ac", note: qsTr("A sharper finish on the same linear switch.") },
        { id: "cherrymx-brown-abs", name: qsTr("Cherry MX Brown"), type: qsTr("Tactile · ABS"), code: "BR", tint: "#d7aa94", note: qsTr("A lighter finish on the tactile switch.") },
        { id: "cherrymx-blue-abs", name: qsTr("Cherry MX Blue"), type: qsTr("Clicky · ABS"), code: "BL", tint: "#a6c6ee", note: qsTr("A bright click with a hard finish.") },
        { id: "cherrymx-black-abs", name: qsTr("Cherry MX Black"), type: qsTr("Linear · ABS"), code: "BK", tint: "#ccc0d8", note: qsTr("A firm bottom-out on ABS keycaps.") }
    ]
    readonly property var selectedPack: packs.find(pack => pack.id === home.pack)
    readonly property var nearbyPacks: packs.filter(pack => pack.id !== home.pack).slice(0, width <= 950 ? 2 : 3)

    function revealFocusedItem(view, item) {
        if (!view || !item) return
        const flickable = view.contentItem
        if (!flickable || flickable.contentHeight <= flickable.height) return
        for (let parentItem = item; parentItem; parentItem = parentItem.parent) {
            if (parentItem !== flickable.contentItem) continue
            const position = item.mapToItem(flickable.contentItem, 0, 0).y
            const top = flickable.contentY
            const bottom = top + flickable.height
            if (position < top)
                flickable.contentY = Math.max(0, position - 8)
            else if (position + item.height > bottom)
                flickable.contentY = Math.min(flickable.contentHeight - flickable.height,
                                              position + item.height - flickable.height + 8)
            return
        }
    }

    onActiveFocusItemChanged: {
        if (library.opened)
            revealFocusedItem(libraryScroll, activeFocusItem)
        else
            revealFocusedItem(scroll, activeFocusItem)
    }

    function previewPlaying(id) {
        return previewPack === id && previewLoader.item && previewLoader.item.playing
    }

    readonly property bool canPreview: home.previewEndpoint !== "" && !home.writing

    function preview(id) {
        if (!canPreview) return
        previewPack = id
        if (previewLoader.item)
            previewLoader.item.playPack(id, home.volumeLevel)
        else {
            pendingPreviewEndpoint = home.previewEndpoint
            previewLoader.active = true
        }
    }

    Loader {
        id: previewLoader
        active: false
        asynchronous: true
        source: "qrc:/KlickyHome/PreviewPlayer.qml"
        onLoaded: {
            item.controller = home
            if (window.canPreview && window.pendingPreviewEndpoint === home.previewEndpoint)
                item.playPack(window.previewPack, home.volumeLevel)
            window.pendingPreviewEndpoint = ""
        }
    }
    color: lightAppearance ? "#fcf7f1" : "#1d1b22"
    palette.text: ink
    palette.buttonText: ink
    palette.windowText: ink
    palette.base: panel
    palette.highlight: accent
    palette.highlightedText: lightAppearance ? "#fff8ff" : "#292035"
    font.family: nunito.name
    font.pixelSize: 15
    readonly property color ink: lightAppearance ? "#2c2331" : "#faf3ee"
    readonly property color muted: lightAppearance ? "#615567" : "#c5b9cf"
    readonly property color panel: lightAppearance ? "#f4ede9" : "#252129"
    readonly property color hover: lightAppearance ? "#ece2ea" : "#392d43"
    readonly property color accent: lightAppearance ? "#624082" : "#ddc3ff"
    readonly property int gutter: width >= 760 ? 48 : 20
    readonly property color line: lightAppearance ? "#ddcfd9" : "#3c3443"
    readonly property color focusRing: lightAppearance ? "#633481" : "#fff3fa"
    readonly property color statusColor: home.outputAvailable
                                         ? (lightAppearance ? "#326543" : "#b8dec1")
                                         : (lightAppearance ? "#954411" : "#ffc692")
    FontLoader { id: nunito; source: "qrc:/Nunito.ttf" }
    readonly property bool canControl: home.confirmed && !home.writing
    onVisibilityChanged: home.setVisible(window.visible && window.visibility !== Window.Minimized)

    component ActionButton: Button {
        id: action
        property bool primary: false
        opacity: enabled ? 1 : 0.45
        implicitHeight: 40
        horizontalPadding: 14
        font.bold: true
        contentItem: Text {
            text: action.text
            font: action.font
            color: action.enabled && action.primary ? (window.lightAppearance ? "#fff8ff" : "#292035") : window.ink
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
        }
        background: Rectangle {
            radius: 10
            color: action.primary && action.enabled
                   ? (action.down ? Qt.darker(window.accent, 1.15) : window.accent)
                   : (action.hovered ? window.hover : window.panel)
            border.color: action.visualFocus ? window.focusRing : window.line
            border.width: action.visualFocus ? 2 : 1
        }
    }

    component PackCard: Frame {
        id: card
        required property var pack
        padding: 9
        background: Rectangle {
            radius: 12
            color: window.panel
            border.color: window.line
        }
        contentItem: RowLayout {
            spacing: 8
            Rectangle {
                implicitWidth: 34
                implicitHeight: 34
                radius: 8
                color: card.pack.tint
                Label {
                    anchors.centerIn: parent
                    text: card.pack.code
                    color: "#211927"
                    font.bold: true
                    font.pixelSize: 12
                    Accessible.ignored: true
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Label {
                    Layout.fillWidth: true
                    text: card.pack.name
                    color: window.ink
                    font.bold: true
                    wrapMode: Text.Wrap
                }
                Label {
                    text: card.pack.type
                    color: window.muted
                    font.pixelSize: 12
                }
            }
            ActionButton {
                text: window.previewPlaying(card.pack.id) ? qsTr("Playing") : qsTr("Preview")
                Accessible.name: window.previewPlaying(card.pack.id)
                                 ? qsTr("Playing %1, %2").arg(card.pack.name).arg(card.pack.type)
                                 : qsTr("Preview %1, %2").arg(card.pack.name).arg(card.pack.type)
                enabled: window.canPreview
                onClicked: window.preview(card.pack.id)
            }
        }
    }

    Dialog {
        id: library
        title: qsTr("Browse sound previews")
        modal: true
        property Item opener
        function openFrom(button) {
            opener = button
            open()
        }
        onOpened: closePreviews.forceActiveFocus(Qt.TabFocusReason)
        onClosed: if (opener) opener.forceActiveFocus(Qt.TabFocusReason)
        parent: Overlay.overlay
        anchors.centerIn: parent
        width: Math.min(parent.width - 32, 480)
        footer: RowLayout {
            spacing: 8
            Label {
                id: previewError
                Layout.fillWidth: true
                Layout.leftMargin: 12
                visible: text.length > 0
                text: previewLoader.status === Loader.Error ? qsTr("Sound preview is unavailable.")
                    : previewLoader.item ? previewLoader.item.notice : ""
                color: window.statusColor
                wrapMode: Text.WordWrap
            }
            Item { Layout.fillWidth: true; visible: !previewError.visible }
            ActionButton {
                id: closePreviews
                Layout.margins: 12
                text: qsTr("Close")
                Accessible.name: qsTr("Close sound previews")
                primary: true
                onClicked: library.close()
            }
        }
        palette.window: window.panel
        palette.windowText: window.ink
        height: Math.min(parent.height - 32, 460)
        contentItem: ScrollView {
            id: libraryScroll
            contentWidth: availableWidth
            clip: true
            ColumnLayout {
                width: libraryScroll.availableWidth
                Repeater {
                    model: window.packs
                    PackCard {
                        required property var modelData
                        pack: modelData
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }

    header: Rectangle {
        implicitHeight: 96
        color: window.color
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: window.line
        }
        RowLayout {
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.right: parent.right
            height: 49
            anchors.leftMargin: window.gutter
            anchors.rightMargin: window.gutter
            spacing: 10
            Image {
                Layout.preferredWidth: 30
                Layout.preferredHeight: 30
                source: "qrc:/mascot-resting.png"
                sourceSize.width: 60
                fillMode: Image.PreserveAspectFit
                Accessible.ignored: true
            }
            Label {
                text: qsTr("Klicky")
                color: window.ink
                font.pixelSize: 20
                font.bold: true
            }
            Item { Layout.fillWidth: true }
            ActionButton {
                text: qsTr("Refresh status")
                onClicked: home.refresh()
            }
            ActionButton {
                text: "◐"
                Accessible.name: window.lightAppearance ? qsTr("Use dark appearance") : qsTr("Use light appearance")
                onClicked: window.lightAppearance = !window.lightAppearance
            }
        }
        Rectangle {
            y: 49
            width: parent.width
            height: 1
            color: window.line
        }
        RowLayout {
            x: window.gutter
            y: 52
            spacing: 8
            Rectangle {
                implicitWidth: homeTab.implicitWidth + 30
                implicitHeight: 37
                radius: 10
                color: window.lightAppearance ? "#e8d8f0" : "#40344b"
                Label {
                    id: homeTab
                    anchors.centerIn: parent
                    text: qsTr("⌂  Home")
                    color: window.accent
                    font.bold: true
                    Accessible.name: qsTr("Home, current page")
                }
            }
            ActionButton {
                id: libraryTab
                text: qsTr("▤  Sound library")
                Accessible.name: qsTr("Sound library")
                onClicked: library.openFrom(libraryTab)
                background: Rectangle {
                    radius: 10
                    color: parent.hovered ? window.hover : "transparent"
                    border.color: parent.visualFocus ? window.focusRing : "transparent"
                }
            }
        }
    }

    ScrollView {
        id: scroll
        anchors.fill: parent
        contentWidth: availableWidth
        contentHeight: body.implicitHeight + 48
        clip: true

        ColumnLayout {
            id: body
            x: window.gutter
            y: 13
            width: scroll.availableWidth - 2 * window.gutter
            spacing: 16

            RowLayout {
                Layout.fillWidth: true
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: qsTr("Home")
                        color: window.ink
                        font.pixelSize: 36
                        font.weight: Font.Black
                        Accessible.role: Accessible.Heading
                    }
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("Your sound, playback and output.")
                        color: window.muted
                        wrapMode: Text.WordWrap
                    }
                }
                Rectangle {
                    implicitWidth: status.implicitWidth + 32
                    implicitHeight: 28
                    radius: height / 2
                    color: "transparent"
                    border.color: window.line
                    Row {
                        anchors.centerIn: parent
                        spacing: 7
                        Rectangle {
                            anchors.verticalCenter: parent.verticalCenter
                            width: 6
                            height: 6
                            radius: 3
                            color: window.statusColor
                        }
                        Label {
                            id: status
                            text: home.confirmed && !home.outputAvailable ? qsTr("Output unavailable") : home.playback
                            color: window.statusColor
                            font.pixelSize: 12
                            font.weight: Font.ExtraBold
                            Accessible.name: text
                        }
                    }
                }
            }

            GridLayout {
                id: panels
                Layout.fillWidth: true
                columns: window.width > 710 ? 2 : 1
                columnSpacing: 16
                rowSpacing: 16

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 430
                    Layout.preferredHeight: panels.columns === 2 ? Math.max(296, controls.implicitHeight) : 255
                    color: "#261533"
                    clip: true
                    Image {
                        anchors.fill: parent
                        source: "qrc:/home-cover.png"
                        sourceSize.width: 960
                        asynchronous: true
                        horizontalAlignment: Image.AlignRight
                        fillMode: Image.PreserveAspectCrop
                        Accessible.ignored: true
                    }
                    Rectangle {
                        anchors.fill: parent
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: "#eb21132e" }
                            GradientStop { position: 0.46; color: "#a521132e" }
                            GradientStop { position: 0.78; color: "#0021132e" }
                        }
                    }
                    Canvas {
                        id: heroCorners
                        anchors.fill: parent
                        onWidthChanged: requestPaint()
                        onHeightChanged: requestPaint()
                        Connections {
                            target: window
                            function onLightAppearanceChanged() { heroCorners.requestPaint() }
                        }
                        onPaint: {
                            const ctx = getContext("2d")
                            ctx.reset()
                            ctx.fillStyle = window.color
                            ctx.fillRect(0, 0, width, height)
                            ctx.beginPath()
                            ctx.roundedRect(0.5, 0.5, width - 1, height - 1, 15, 15)
                            ctx.globalCompositeOperation = "destination-out"
                            ctx.fill()
                            ctx.globalCompositeOperation = "source-over"
                            ctx.strokeStyle = "#6a4878"
                            ctx.stroke()
                        }
                    }
                    ColumnLayout {
                        anchors.left: parent.left
                        anchors.leftMargin: 24
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width * 0.50
                        spacing: 8
                        Label {
                            text: qsTr("Selected sound pack")
                            color: "#ead4fa"
                            font.pixelSize: 12
                            font.bold: true
                            font.letterSpacing: 1.2
                            font.capitalization: Font.AllUppercase
                        }
                        Label {
                            Layout.fillWidth: true
                            text: window.selectedPack ? window.selectedPack.name : home.pack || qsTr("Sound pack unconfirmed")
                            color: "#fff7ef"
                            font.pixelSize: panels.columns === 2 ? 42 : 32
                            font.weight: Font.Black
                            wrapMode: Text.Wrap
                            Accessible.role: Accessible.Heading
                            Accessible.name: qsTr("Sound pack: %1").arg(text)
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: Boolean(window.selectedPack)
                            text: window.selectedPack ? window.selectedPack.note : ""
                            color: "#f3e5f4"
                            wrapMode: Text.WordWrap
                        }
                        ActionButton {
                            visible: Boolean(window.selectedPack)
                            text: window.selectedPack && window.previewPlaying(window.selectedPack.id) ? qsTr("Playing") : qsTr("▶ Preview")
                            Accessible.name: window.selectedPack && window.previewPlaying(window.selectedPack.id)
                                             ? qsTr("Playing selected sound pack") : qsTr("Preview selected sound pack")
                            primary: true
                            contentItem: Label {
                                text: parent.text
                                color: "#31213b"
                                font.bold: true
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                            }
                            background: Rectangle {
                                radius: 10
                                color: parent.down ? "#ddc3ff" : "#f2dbff"
                                border.color: parent.visualFocus ? "#fff7ef" : "transparent"
                            }
                            enabled: window.canPreview
                            onClicked: window.preview(window.selectedPack.id)
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: Boolean(window.selectedPack) || previewLoader.status === Loader.Error
                            text: previewLoader.status === Loader.Error ? qsTr("Sound preview is unavailable.")
                                  : previewLoader.item && previewLoader.item.notice ? previewLoader.item.notice
                                  : window.canPreview ? qsTr("Previews follow Volume and play through Klicky’s confirmed output.")
                                  : qsTr("Preview needs a confirmed Klicky output.")
                            color: "#f3e5f4"
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                        }
                    }
                }

                Frame {
                    id: controls
                    Layout.fillWidth: true
                    Layout.preferredWidth: 222
                    Layout.alignment: Qt.AlignTop
                    Layout.minimumHeight: panels.columns === 2 ? 296 : 0
                    padding: 12
                    background: Rectangle {
                        radius: 16
                        color: window.panel
                        border.color: window.line
                    }
                    contentItem: ColumnLayout {
                        spacing: 6
                        Label {
                            text: qsTr("Playback")
                            color: window.ink
                            font.bold: true
                            font.pixelSize: 21
                            Accessible.role: Accessible.Heading
                        }
                        Label {
                            Layout.fillWidth: true
                            text: !home.confirmed ? qsTr("Refresh status before using playback controls.")
                                  : !home.outputAvailable ? qsTr("Keyboard playback is waiting for an audio output.")
                                  : home.paused ? (window.canPreview ? qsTr("Preview sounds while keyboard playback is paused.")
                                                                     : qsTr("Keyboard playback is paused."))
                                  : home.volumeLevel === 0 ? qsTr("Keyboard playback is muted.")
                                  : qsTr("Keyboard playback is enabled.")
                            color: window.muted
                            wrapMode: Text.WordWrap
                            Accessible.name: text
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 7
                            ActionButton {
                                Layout.fillWidth: true
                                primary: home.outputAvailable
                                text: home.paused ? qsTr("Resume") : qsTr("Pause")
                                enabled: window.canControl
                                onClicked: home.togglePause()
                            }
                            ActionButton {
                                Layout.fillWidth: true
                                text: home.confirmed && home.volumeLevel === 0 ? qsTr("Unmute") : qsTr("Mute")
                                enabled: window.canControl
                                onClicked: {
                                    volume.discardEdit()
                                    home.toggleMute()
                                }
                            }
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            Label {
                                Layout.fillWidth: true
                                text: qsTr("Volume")
                                color: window.ink
                                font.bold: true
                            }
                            Label {
                                text: home.confirmed ? qsTr("%1%").arg(volume.value) : qsTr("Unconfirmed")
                                color: window.muted
                                Accessible.name: !home.confirmed ? qsTr("Volume unconfirmed")
                                                 : volume.value === home.volume ? qsTr("Confirmed volume: %1%").arg(home.volume)
                                                 : qsTr("Proposed volume: %1%. Confirmed volume: %2%").arg(volume.value).arg(home.volume)
                            }
                        }
                        Slider {
                            id: volume
                            Layout.fillWidth: true
                            from: 0
                            to: 100
                            stepSize: 1
                            enabled: window.canControl
                            Accessible.name: qsTr("Volume percent")
                            property int pendingValue: -1
                            property bool movedDuringPress: false

                            function discardEdit() {
                                commitVolume.stop()
                                pendingValue = -1
                                movedDuringPress = false
                                value = home.volume
                            }

                            function queueEdit() {
                                pendingValue = value
                                commitVolume.restart()
                            }

                            function submitEdit() {
                                if (pendingValue < 0 || pressed || !window.canControl) return
                                const next = pendingValue
                                pendingValue = -1
                                if (next !== home.volume) home.setVolume(next)
                            }

                            onMoved: {
                                if (pressed) movedDuringPress = true
                                else queueEdit()
                            }
                            onPressedChanged: {
                                if (pressed) {
                                    movedDuringPress = false
                                    commitVolume.stop()
                                } else if (movedDuringPress) {
                                    queueEdit()
                                } else if (pendingValue >= 0) {
                                    commitVolume.restart()
                                } else if (home.confirmed) {
                                    value = home.volume
                                }
                            }
                            background: Rectangle {
                                x: volume.leftPadding
                                y: volume.topPadding + (volume.availableHeight - height) / 2
                                width: volume.availableWidth
                                height: 6
                                radius: 3
                                color: "#49414f"
                                Rectangle {
                                    width: volume.visualPosition * parent.width
                                    height: parent.height
                                    radius: 3
                                    color: window.accent
                                }
                            }
                            handle: Rectangle {
                                x: volume.leftPadding + volume.visualPosition * (volume.availableWidth - width)
                                y: volume.topPadding + (volume.availableHeight - height) / 2
                                implicitWidth: 16
                                implicitHeight: 16
                                radius: 8
                                color: window.accent
                                border.color: volume.visualFocus ? window.focusRing : "#705488"
                                border.width: volume.visualFocus ? 3 : 1
                            }
                        }
                        Timer {
                            id: commitVolume
                            interval: 220
                            onTriggered: volume.submitEdit()
                        }
                        Label {
                            text: qsTr("Audio output")
                            color: window.ink
                            font.bold: true
                            Accessible.role: Accessible.Heading
                        }
                        ComboBox {
                            id: outputPicker
                            Layout.fillWidth: true
                            implicitHeight: 39
                            model: home.outputsReady ? home.outputs : []
                            textRole: "name"
                            valueRole: "key"
                            currentIndex: indexOfValue(home.outputKey)
                            displayText: {
                                const selected = home.outputs.find(output => output.key === home.outputKey)
                                return selected ? selected.name : qsTr("Selected device")
                            }
                            enabled: window.canControl && home.canChooseOutput
                            Accessible.name: qsTr("Audio output")
                            Connections {
                                target: outputPicker.popup
                                function onAboutToShow() { home.listOutputs() }
                            }
                            onActivated: index => {
                                if (home.outputsReady) home.selectOutput(index)
                                currentIndex = Qt.binding(() => indexOfValue(home.outputKey))
                            }
                            background: Rectangle {
                                radius: 9
                                color: window.color
                                border.color: outputPicker.visualFocus ? window.focusRing : window.line
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            text: home.output
                            color: window.muted
                            font.pixelSize: 13
                            wrapMode: Text.Wrap
                            Accessible.name: qsTr("Output: %1").arg(text)
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            visible: home.confirmed && !home.outputAvailable
                            ActionButton {
                                Layout.fillWidth: true
                                visible: home.canChooseOutput
                                text: qsTr("Choose output")
                                primary: true
                                enabled: outputPicker.enabled
                                onClicked: {
                                    outputPicker.forceActiveFocus()
                                    outputPicker.popup.open()
                                }
                            }
                            ActionButton {
                                Layout.fillWidth: true
                                visible: home.canRetry
                                text: qsTr("Retry output")
                                enabled: window.canControl
                                onClicked: home.retryOutput()
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            visible: text.length > 0
                            text: home.notice
                            color: window.statusColor
                            wrapMode: Text.WordWrap
                            Accessible.name: text
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Label {
                    Layout.fillWidth: true
                    text: qsTr("More sounds")
                    color: window.ink
                    font.pixelSize: 21
                    font.weight: Font.ExtraBold
                    Accessible.role: Accessible.Heading
                }
                ActionButton {
                    id: browseLibrary
                    text: qsTr("Browse library →")
                    implicitHeight: 31
                    onClicked: library.openFrom(browseLibrary)
                    contentItem: Label {
                        text: parent.text
                        color: window.accent
                        font.bold: true
                        verticalAlignment: Text.AlignVCenter
                    }
                    background: Rectangle {
                        radius: 8
                        color: parent.hovered ? window.hover : "transparent"
                        border.color: parent.visualFocus ? window.focusRing : "transparent"
                    }
                }
            }
            GridLayout {
                Layout.fillWidth: true
                columns: window.width <= 530 ? 1 : window.nearbyPacks.length
                columnSpacing: 10
                rowSpacing: 10
                Repeater {
                    model: window.nearbyPacks
                    PackCard {
                        required property var modelData
                        pack: modelData
                        Layout.fillWidth: true
                    }
                }
            }
        }
    }

    Connections {
        target: home
        property bool wasConfirmed: false
        property bool wasWriting: false
        property int previousVolume: -1
        function onChanged() {
            if (window.pendingPreviewEndpoint !== home.previewEndpoint || home.writing)
                window.pendingPreviewEndpoint = ""
            if (!home.confirmed) {
                commitVolume.stop()
                volume.pendingValue = -1
            }
            if (home.confirmed && !volume.pressed && volume.pendingValue < 0
                    && (!wasConfirmed || (wasWriting && !home.writing)
                    || (previousVolume >= 0 && volume.value === previousVolume))) {
                volume.value = home.volume
            }
            previousVolume = home.volume
            wasConfirmed = home.confirmed
            wasWriting = home.writing
            if (window.canControl && volume.pendingValue >= 0 && !commitVolume.running)
                Qt.callLater(volume.submitEdit)
        }
    }
}
