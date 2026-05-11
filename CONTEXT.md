# Glance Translate — DMS Plugin

A DankMaterialShell (DMS) bar widget plugin for translating text, built with QML/JavaScript.

## Language

**Bar Pill**: The small icon in the DMS bar that shows the translation widget. A single translate icon, no text.

**Popout Panel**: The floating panel that appears when the bar pill is clicked or the hotkey is pressed. Contains an input field and translation result area.

**Primary Selection**: The X11/Wayland primary clipboard content, populated when text is selected (not copied). Auto-read when the panel opens.

**Translate-shell**: The `trans` CLI tool that handles multi-engine translation with auto source-language detection. The single translation backend for this plugin.

**Engine**: A translation backend selectable via translate-shell's `-e` flag (google, deepl, bing, yandex, apertium, etc.).

**Target Language**: The language to translate into. Default: zh-CN. Configurable in plugin settings.

## Relationships

- A **Bar Pill** click or hotkey triggers the **Popout Panel**
- The **Popout Panel** auto-reads **Primary Selection** on open; if non-empty, auto-translates
- The **Popout Panel** also has a manual input field for typed text
- All translation goes through **Translate-shell**, using whichever **Engine** is configured
- The **Popout Panel** closes on focus loss (standard DMS popout behavior)

## Example dialogue

> **Dev:** "When the panel opens and primary selection has Chinese text, what happens?"
> **User:** "Translate it to English — the target language is for the output direction. Source is always auto-detected."
>
> **Dev:** "What if the user wants to translate English to Japanese?"
> **User:** "Change target language in settings to ja."

## Flagged ambiguities

- "Auto-detect" always refers to the **source** language (translate-shell's default behavior). Target language is never auto-detected — it's a fixed setting.
- "Close" means lose-focus-close, not a manual dismiss button. Consistent with other DMS popouts.

## Design decisions

- Pure QML/JS implementation. No Rust, no GTK4, no Layer Shell. The existing Rust codebase (~/projects/glance/) is a separate project and will not be used.
- Plugin intended for publication in the DMS plugin registry (https://github.com/AvengeMedia/dms-plugin-registry).
- All UI text in English for international audience.
