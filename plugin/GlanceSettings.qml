import QtQuick
import qs.Modules.Plugins

PluginSettings {
	pluginId: "glance"

	StringSetting {
		key: "targetLang"
		label: "Target Language"
		description: "BCP-47 language code"
		defaultValue: "zh-CN"
		placeholder: "e.g. zh-CN, ja, en, de"
	}

	StringSetting {
		key: "engine"
		label: "Translation Engine"
		description: "translate-shell engine name"
		defaultValue: "google"
		placeholder: "google, deepl, bing, yandex, apertium"
	}
}
