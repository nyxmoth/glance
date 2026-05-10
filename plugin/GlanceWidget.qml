import QtQuick
import Quickshell
import Quickshell.Io
import qs.Common
import qs.Services
import qs.Modules.Plugins

PluginComponent {
	id: root

	layerNamespacePlugin: "glance-translate"
	popoutWidth: 400
	popoutHeight: 300

	Component.onCompleted: {
		depCheck.running = true
	}

	Process {
		id: depCheck
		command: ["which", "trans"]
		onExited: function(code) {
			if (code !== 0) {
				ToastService.showError(
					"Glance: translate-shell not installed",
					"Install with: sudo apt install translate-shell"
				)
			}
		}
	}

	horizontalBarPill: DankIcon {
		name: "translate"
		size: Theme.iconSize
		color: Theme.primary
	}

	verticalBarPill: DankIcon {
		name: "translate"
		size: Theme.iconSize
		color: Theme.primary
		anchors.horizontalCenter: parent.horizontalCenter
	}

	popoutContent: PopoutComponent {
		id: popout

		headerText: "Translate"
		showCloseButton: true

		property bool translating: false
		property string resultText: ""
		property string errorText: ""
		property bool _settingInput: false

		property string targetLang: pluginData.targetLang || "zh-CN"
		property string engine: pluginData.engine || "google"

		SelectionReader { id: selectionReader }
		TranslationEngine { id: translationEngine }

		function doTranslate(text) {
			if (!text || text.length === 0) return
			popout.translating = true
			popout.errorText = ""
			popout.resultText = ""
			translationEngine.translate(text, popout.targetLang, popout.engine, function(res) {
				popout.translating = false
				if (res.error) {
					popout.errorText = res.error
				} else {
					popout.resultText = res.result
				}
			})
		}

		Timer {
			id: debounceTimer
			interval: 500
			onTriggered: {
				var t = inputArea.text.trim()
				if (t.length > 0) popout.doTranslate(t)
			}
		}

		Column {
			anchors.fill: parent
			anchors.margins: Theme.padding
			spacing: Theme.padding

			TextArea {
				id: inputArea
				width: parent.width
				height: 80
				placeholderText: "Enter text to translate..."
				wrapMode: TextArea.Wrap
				onTextChanged: if (!popout._settingInput) debounceTimer.restart()
			}

			Item {
				width: parent.width
				height: parent.height - inputArea.height - parent.spacing

				StyledText {
					anchors.centerIn: parent
					visible: popout.translating
					text: "Translating..."

					SequentialAnimation on opacity {
						running: popout.translating
						loops: Animation.Infinite
						NumberAnimation { from: 1.0; to: 0.3; duration: 800 }
						NumberAnimation { from: 0.3; to: 1.0; duration: 800 }
					}
				}

				Column {
					anchors.fill: parent
					visible: !popout.translating && (popout.resultText.length > 0 || popout.errorText.length > 0)
					spacing: Theme.padding / 2

					Flickable {
						id: resultFlickable
						width: parent.width
						height: parent.height - copyButton.height - parent.spacing
						clip: true
						contentHeight: resultLabel.implicitHeight
						contentWidth: width

						StyledText {
							id: resultLabel
							text: popout.errorText.length > 0 ? popout.errorText : popout.resultText
							color: popout.errorText.length > 0 ? Theme.error : Theme.foreground
							wrapMode: Text.Wrap
							width: resultFlickable.width
						}
					}

					DankIcon {
						id: copyButton
						name: "content-copy"
						visible: popout.resultText.length > 0
						opacity: copyButton.visible ? (copyButtonArea.containsMouse ? 1.0 : 0.6) : 0

						MouseArea {
							id: copyButtonArea
							anchors.fill: parent
							hoverEnabled: true
							cursorShape: Qt.PointingHandCursor
							onClicked: Quickshell.execDetached(["wl-copy", popout.resultText])
						}

						Behavior on opacity { NumberAnimation { duration: 150 } }
					}
				}
			}
		}

		onVisibleChanged: if (visible) {
			popout.translating = false
			popout.resultText = ""
			popout.errorText = ""
			inputArea.text = ""
			selectionReader.readPrimarySelection(function(text) {
				if (!popout.visible) return
				var trimmed = text.trim()
				if (trimmed.length > 0) {
					popout._settingInput = true
					inputArea.text = trimmed
					popout._settingInput = false
					popout.doTranslate(trimmed)
				}
			})
		}
	}
}
