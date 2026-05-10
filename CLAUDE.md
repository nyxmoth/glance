# Glance Translate — DMS Plugin

A DankMaterialShell (DMS) bar widget plugin for translating text, built with QML/JavaScript on Quickshell runtime. Uses translate-shell CLI for multi-engine translation with auto source-language detection.

## Architecture

- Pure QML/JS — no Rust backend (ADR 0001)
- DMS plugin lives in `plugin/` directory (new, to be created)
- Existing Rust code in `src/` is the legacy standalone app — NOT carried forward
- Translation backend: `trans` CLI (translate-shell)
- Selection reading: `wl-paste --primary -n`

## Key Files to Read First

- `CONTEXT.md` — domain glossary and relationships
- `docs/prd/2025-05-10-glance-translate-dms-plugin.md` — full PRD with implementation decisions
- `docs/adr/0001-pure-qml-no-rust.md` — why we chose QML over Rust

## DMS Plugin API Quick Reference

```qml
import QtQuick
import Quickshell
import Quickshell.Io
import qs.Common            // Theme, DankIcon, StyledText
import qs.Services          // ToastService, SessionData
import qs.Modules.Plugins   // PluginComponent, PluginSettings, PopoutComponent
```

- PluginComponent: bar widget with popout support
- PopoutComponent: floating panel with header + close button
- Process + SplitParser: run CLI commands, capture stdout/stderr
- PluginSettings + StringSetting: persistent user configuration
- pluginData: auto-synced settings object

## DMS IPC Commands

```bash
dms ipc call plugins reload glance    # hot-reload plugin
dms ipc call plugins list             # list all plugins
dms ipc call widget toggle glance     # toggle popout via CLI
```

## Commands

- No build step — QML is interpreted at runtime
- Test: `dms ipc call plugins reload glance` then click bar icon
- No automated unit testing — all QA is manual

## Conventions

- All UI text in English for international audience
- Use Theme.* tokens for all colors/spacing/typography — NO hardcoded colors
- plugin.json id: "glance"
- layerNamespacePlugin: "glance-translate"

## Issue Tracker

Linear (managed by Hermes Agent via GraphQL API). Issues: HER-52 through HER-57.

## Agent Skills

### Issue Tracker
Type: Linear. CLI: Hermes Agent (GraphQL API).

### Triage Labels
- needs-triage, needs-info, ready-for-agent, ready-for-human, wontfix

### Domain Docs
Single-context: CONTEXT.md + docs/adr/
