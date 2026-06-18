import QtQuick
import Quickshell.Io

Item {
	id: root

	// Free engines that don't require API keys, in fallback order
	property var _fallbackEngines: ["google", "bing"]

	// Normalize multi-line text for translation: join soft-wrapped lines within a
	// paragraph into coherent sentences, preserve blank-line paragraph breaks.
	// translate-shell's brief mode handles each \n as a separate source, which
	// fragments soft-wrapped prose and mangles CRLF; feeding it \n\n-separated
	// paragraphs yields coherent, well-structured translations.
	function _normalizeText(text) {
		if (!text) return ""
		// 1. Unify line endings (CRLF / CR -> LF)
		var t = text.replace(/\r\n/g, "\n").replace(/\r/g, "\n")
		// 2. Trim outer whitespace
		t = t.replace(/^\s+/, "").replace(/\s+$/, "")
		// 3. Split on blank-line paragraph breaks (2+ newlines)
		var paragraphs = t.split(/\n{2,}/)
		// 4. Within each paragraph: soft-wrap newline -> single space, collapse runs
		var cleaned = []
		for (var i = 0; i < paragraphs.length; i++) {
			var p = paragraphs[i]
				.replace(/[ \t]*\n[ \t]*/g, " ")
				.replace(/[ \t]{2,}/g, " ")
				.replace(/^\s+/, "").replace(/\s+$/, "")
			if (p.length > 0) cleaned.push(p)
		}
		// 5. Rejoin paragraphs with a blank line
		return cleaned.join("\n\n")
	}

	function translate(text, targetLang, engine, callback) {
		text = _normalizeText(text)
		if (!text || text.length === 0) {
			callback({ error: "Nothing to translate." })
			return
		}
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
