# Pure QML/JS — no Rust backend

The plugin is implemented entirely in QML and JavaScript on the DMS/Quickshell platform, with translation delegated to the `trans` (translate-shell) CLI. The existing Glance Rust/GTK4/Layer Shell codebase (~10 source files, 89 tests, multi-engine with Google/DeepL/Baidu/Youdao/LibreTranslate) is not carried forward.

**Why not keep the Rust backend?** DMS plugins are QML-first. Bridging Rust into QML (via DBus, stdin/stdout JSON, or a custom QML plugin) would add a deployment dependency — users would need to compile and install a Rust binary alongside the QML plugin. That defeats the "install from registry and go" experience. Translate-shell provides the same multi-engine capability as a single system package, and QML's `Process` component can call it directly. The cost is losing the custom API integrations (Baidu/Youdao specific endpoints, LibreTranslate self-hosted), but translate-shell covers the engines most users need.
