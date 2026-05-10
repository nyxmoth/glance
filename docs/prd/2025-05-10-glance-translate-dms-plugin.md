# Glance Translate — DMS Plugin PRD

## Problem Statement

DankMaterialShell users who work with multiple languages have no built-in way to quickly translate text from their desktop. The existing DankTranslate plugin only works through the launcher (type a query), which interrupts workflow — the user must open the launcher, type the text, then find the result. There is no way to translate text that is already selected on screen, and no way to trigger translation from a persistent bar widget with a keyboard shortcut.

## Solution

A DMS bar widget plugin that provides one-click (or hotkey) access to translation. When opened, it automatically reads the user's primary selection (text currently highlighted on screen) and translates it. Users can also type or paste text manually into the input field. All translation is handled by translate-shell, supporting multiple engines (Google, DeepL, Bing, etc.) with automatic source-language detection. The panel closes automatically on focus loss, consistent with other DMS popouts.

## User Stories

1. As a multilingual desktop user, I want to see a translate icon in my bar, so that I know translation is always one click away.
2. As a developer reading English documentation, I want to select Chinese text and click the translate icon, so that I instantly see the English translation without switching apps.
3. As a developer reading English documentation, I want to select English text and click the translate icon, so that I instantly see the Chinese translation.
4. As a user, I want to press a keyboard shortcut to open the translation panel, so that I can translate without touching the mouse.
5. As a user, I want the translation panel to automatically translate whatever text I have selected when it opens, so that I don't need to copy/paste manually.
6. As a user, I want to type or paste text into the panel's input field, so that I can translate arbitrary text that isn't selected on screen.
7. As a user, I want the panel to close automatically when I click elsewhere, so that it doesn't clutter my screen.
8. As a user, I want to choose my target language in settings, so that I can translate into languages other than Chinese.
9. As a user, I want to choose which translation engine to use in settings, so that I can use DeepL or Bing instead of Google if I prefer.
10. As a user, I want source language to be auto-detected, so that I never need to specify what language I'm translating from.
11. As a user, I want to see a loading indicator while translation is in progress, so that I know the plugin is working and hasn't frozen.
12. As a user, I want to see a clear error message if translation fails, so that I can diagnose the problem (e.g. no network, missing translate-shell).
13. As a user, I want to copy the translation result to clipboard with one click, so that I can paste it elsewhere.
14. As a DMS theme user, I want the plugin to follow my DMS theme colors, so that it looks consistent with the rest of my desktop.
15. As a user on a vertical bar, I want the translate icon to look correct in vertical orientation, so that it fits my bar layout.
16. As a niri user, I want the plugin to work on my compositor, so that I'm not limited to Sway or Hyprland.
17. As a new DMS user, I want to install this plugin from the plugin registry with one click, so that I don't need to manually clone repos.
18. As a user, I want the plugin to check that translate-shell is installed and show a helpful message if it's missing, so that I know what dependency to install.

## Implementation Decisions

### Module 1: Selection Reader

A QML Component wrapping `wl-paste --primary -n` via Quickshell's `Process` API. Exposes a single function `readPrimarySelection(callback)` that returns the current primary selection text or an empty string. Internally handles process lifecycle, timeout (2 seconds), and stderr. Uses `Quickshell.Io.Process` with `SplitParser` on stdout to capture output line-by-line, joining on completion.

### Module 2: Translation Engine

A QML Component wrapping translate-shell (`trans`). Exposes `translate(text, targetLang, engine, callback)`. Constructs the command as `trans -no-auto -b -t <targetLang> -e <engine> -- <text>`. The `-b` flag produces brief output (translation only, no dictionary details). Source language is left unspecified so translate-shell auto-detects. Uses `Quickshell.Io.Process` with `SplitParser` on both stdout and stderr. On exit code 0, joins stdout lines as the result. On non-zero exit, reports stderr as the error.

Engine choices exposed in settings: google, deepl, bing, yandex, apertium, hunspell.

### Module 3: Popout Panel UI

Uses DMS `PluginComponent` with `popoutContent` pointing to a `PopoutComponent`. The PopoutComponent contains:
- Header: "Translate" with close button
- Input area: a `TextArea` for manual text entry
- Action row: a small "paste from selection" button and a "copy result" button
- Result area: a `StyledText` displaying the translation or error
- Loading indicator: shown while translate-shell process is running

On panel open: calls Selection Reader. If non-empty text is returned, immediately triggers Translation Engine. The input field is pre-populated with the selection text so the user can see what was translated.

On manual input: a 500ms debounce timer triggers translation after the user stops typing.

The popout uses `layerNamespacePlugin: "glance-translate"` for a unique layer namespace. Width ~400px, height ~300px.

### Module 4: Settings

Uses DMS `PluginSettings` with three configuration options:
- **Target Language** (StringSetting): BCP-47 language code, default "zh-CN", placeholder "e.g. zh-CN, ja, en, de"
- **Engine** (StringSetting): translate-shell engine name, default "google", placeholder "google, deepl, bing, yandex, apertium"
- **Hotkey Hint** (informational text): explains how to bind a keybind in niri config using `dms ipc call widget toggle glance`

Settings auto-sync via `pluginData` — the widget reads `pluginData.targetLang` and `pluginData.engine` with defaults.

### Module 5: Plugin Manifest & Registry

**plugin.json:**
- `id`: "glance"
- `name`: "Glance Translate"
- `type`: "widget"
- `capabilities`: ["dankbar-widget"]
- `icon`: "translate"
- `dependencies`: ["trans", "wl-clipboard"]
- `compositors`: "any"

**Bar pill**: A single `DankIcon` with name "translate" in both horizontal and vertical orientations. No text.

**Registry submission**: PR to `AvengeMedia/dms-plugin-registry` with README, screenshot, and plugin.json.

### Dependency Check

On `Component.onCompleted`, run `which trans` via Process. If not found, show a toast error: "Glance: translate-shell not installed. Install with your package manager." The plugin still loads but translation will fail gracefully with an error message in the panel.

## Testing Decisions

- Good test: verify that the translate-shell command is constructed correctly for different engines and target languages. This can be done by running `trans` manually and checking output.
- Good test: verify that `wl-paste --primary -n` returns selected text. Manual test on Wayland.
- Good test: verify the popout opens, shows loading, displays result, closes on focus loss.
- No automated unit testing framework for QML plugins — all testing is manual QA.
- Test on both niri and Sway if possible to verify compositor compatibility.
- Test with translate-shell missing to verify the graceful error path.
- Test with empty selection to verify the manual-input-only path works.

## Out of Scope

- Offline translation (translate-shell requires network for most engines)
- Translation history or saved translations
- Pronunciation / text-to-speech of translations
- OCR-based translation (translate text in images)
- Automatic translation on every selection change (this was the old Glance behavior with the floating T button — dropped in favor of explicit trigger)
- Supporting the old Rust/GTK4/Layer Shell codebase
- Control Center widget integration
- Launcher integration (DankTranslate already covers this use case)
- Desktop widget mode

## Further Notes

- This plugin replaces the standalone Glance Rust application for the DMS ecosystem. The Rust codebase remains as a separate project for non-DMS users.
- translate-shell must be installed system-wide. On Ubuntu/Debian: `sudo apt install translate-shell`. On Arch: `pacman -S translate-shell`.
- wl-clipboard must be installed for primary selection reading (`wl-paste`). This is already a DMS dependency so most users will have it.
- The plugin follows DMS theme conventions: uses `Theme.*` tokens for colors, spacing, and typography. No hardcoded colors.

## QA Strategy

Each vertical slice (module) should be QA'd independently:

1. **Selection Reader**: Select text in a terminal, open panel, verify input field is pre-populated. Select text in a browser, repeat. Test with empty selection.
2. **Translation Engine**: Type English text, verify Chinese result. Type Chinese text, verify English result (auto-detect). Switch engine to bing in settings, verify it still works. Disconnect network, verify error message.
3. **Popout Panel**: Open via bar click. Open via hotkey. Type text, verify debounce works. Click outside, verify panel closes. Click "copy result", verify clipboard content.
4. **Settings**: Change target language to "ja", translate English, verify Japanese output. Change engine, verify it takes effect. Restart DMS, verify settings persist.
5. **Missing dependency**: Uninstall translate-shell, restart DMS, verify toast error. Re-install, verify recovery.
6. **Registry readiness**: Fresh install on another machine via `dms plugins install`, verify it works without manual setup beyond installing `trans`.
