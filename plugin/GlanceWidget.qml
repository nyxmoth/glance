import QtQuick
import Quickshell
import qs.Common
import qs.Modules.Plugins

PluginComponent {
	id: root

	layerNamespacePlugin: "glance-translate"
	popoutWidth: 400
	popoutHeight: 300

	horizontalBarPill: DankIcon {
		name: "translate"
	}

	verticalBarPill: DankIcon {
		name: "translate"
		anchors.centerIn: parent
	}

	popoutContent: PopoutComponent {
		headerText: "Translate"
		showCloseButton: true
	}
}
