import QtQuick
import Quickshell.Io

Item {
	id: root

	// Free engines that don't require API keys, in fallback order
	property var _fallbackEngines: ["google", "bing"]

	function translate(text, targetLang, engine, callback) {
		// Build the fallback chain: primary engine first, then remaining free engines
		var chain = [engine]
		for (var i = 0; i < _fallbackEngines.length; i++) {
			if (_fallbackEngines[i] !== engine) chain.push(_fallbackEngines[i])
		}
		_tryChain(text, targetLang, chain, 0, null, callback)
	}

	// Try engines one by one; on failure, advance to next in chain
	function _tryChain(text, targetLang, chain, index, lastError, callback) {
		if (index >= chain.length) {
			// All engines exhausted — return last error
			callback({ error: lastError || "All translation engines failed." })
			return
		}

		var currentEngine = chain[index]
		var wrapper = procComponent.createObject(root, {
			_currentEngine: currentEngine,
			_callback: function(res) {
				wrapper.destroy()
				if (res.result !== undefined) {
					callback({ result: res.result, engine: currentEngine })
				} else {
					_tryChain(text, targetLang, chain, index + 1, res.error, callback)
				}
			},
		})
		wrapper._start(text, targetLang, currentEngine)
	}

	Component {
		id: procComponent

		Item {
			id: procWrapper

			property string _currentEngine: ""
			property var _callback: null
			property var _stdoutLines: []
			property string _stderrText: ""

			function _start(text, targetLang, engine) {
				_stdoutLines = []
				_stderrText = ""
				proc.command = ["trans", "-no-auto", "-b", "-t", targetLang, "-e", engine, "--", text]
				proc.running = true
				_timeoutTimer.start()
			}

			Process {
				id: proc

				stdout: SplitParser {
					onRead: data => {
						procWrapper._stdoutLines.push(data)
					}
				}

				stderr: SplitParser {
					onRead: data => {
						procWrapper._stderrText += data
					}
				}

				onExited: (code, status) => {
					_timeoutTimer.stop()
					if (procWrapper._callback) {
						if (code === 0) {
							procWrapper._callback({ result: procWrapper._stdoutLines.join("\n") })
						} else {
							procWrapper._callback({ error: procWrapper._friendlyError(code, procWrapper._stderrText) })
						}
					}
				}
			}

			Timer {
				id: _timeoutTimer
				interval: 15000
				onTriggered: {
					proc.running = false
					if (procWrapper._callback) {
						procWrapper._callback({ error: "Translation timed out." })
					}
				}
			}

			function _friendlyError(code, stderr) {
				var s = stderr.toLowerCase()
				if (s.includes("429") || s.includes("too many"))
					return "Rate limited by " + _currentEngine + "."
				if (s.includes("403") || s.includes("forbidden"))
					return "Access denied by " + _currentEngine + "."
				if (s.includes("network") || s.includes("connection") || s.includes("resolve") || s.includes("timeout"))
					return "Network error."
				if (s.length > 0)
					return stderr
				return "Translation failed (exit code " + code + ")."
			}
		}
	}
}
