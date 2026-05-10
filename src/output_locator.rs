//! 焦点屏幕定位器。
//!
//! Wayland 安全模型 + niri logind session 使得获取鼠标绝对位置不可行：
//! - `surface_at_position()`: GTK4/Wayland 不工作
//! - `xdotool`: 返回 XWayland 缓存值
//! - Layer Shell overlay + EventControllerMotion: niri 不发送 pointer 事件
//! - evdev/libinput: logind session 独占输入设备
//!
//! 替代方案：通过 niri IPC 获取焦点窗口所在 output，在屏幕右下角显示浮动按钮。

use std::io::{Read, Write};

/// 获取焦点窗口所在 output 的名称。
/// 返回 (output_name, output_logical_position, output_logical_size)。
pub fn focused_output() -> Option<(String, OutputGeo)> {
    let ws_data = niri_ipc("\"Workspaces\"")?;
    let out_data = niri_ipc("\"Outputs\"")?;

    // 找到焦点 workspace
    let ws_id = ws_data
        .get("Ok")?
        .get("Workspaces")?
        .as_array()?
        .iter()
        .find(|ws| ws.get("is_active").and_then(|v| v.as_bool()) == Some(true)
            && ws.get("is_focused").and_then(|v| v.as_bool()) == Some(true))
        .and_then(|ws| ws.get("output"))
        .and_then(|v| v.as_str())
        .map(String::from)?;

    // 获取 output 几何信息
    let outputs = out_data.get("Ok")?.get("Outputs")?.as_object()?;
    let _out = outputs.get(&ws_id)?;

    // niri Outputs JSON 格式: { "DP-1": { "name": "DP-1", ... } }
    // 但位置信息不在 JSON 里，需要从 GDK 获取
    Some((ws_id.clone(), OutputGeo::from_gdk(&ws_id)?))
}

/// Output 几何信息（全局坐标）
pub struct OutputGeo {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl OutputGeo {
    /// 从 GDK Monitor 列表中查找指定 output 的几何信息。
    /// 需要在 GTK 主线程调用。
    pub fn from_gdk(connector: &str) -> Option<Self> {
        use gtk4::gdk::Display;
        use gtk4::gio::prelude::ListModelExt;
        use gtk4::prelude::*;

        let display = Display::default()?;
        let monitors = display.monitors();

        for i in 0..monitors.n_items() {
            let mon: Option<gtk4::gdk::Monitor> =
                monitors.item(i).and_then(|o| o.downcast().ok());
            if let Some(mon) = mon {
                if mon.connector().map(|c| c.to_string()) == Some(connector.to_string()) {
                    let geo = mon.geometry();
                    return Some(OutputGeo {
                        x: geo.x(),
                        y: geo.y(),
                        w: geo.width(),
                        h: geo.height(),
                    });
                }
            }
        }
        None
    }

    /// 右下角坐标（留出边距）
    pub fn bottom_right(&self, margin: i32) -> (i32, i32) {
        (self.x + self.w - margin, self.y + self.h - margin)
    }
}

/// 发送 JSON 请求到 niri IPC socket 并返回解析结果。
fn niri_ipc(request: &str) -> Option<serde_json::Value> {
    let socket_path = std::env::var("NIRI_SOCKET").ok()?;
    let mut stream = std::os::unix::net::UnixStream::connect(&socket_path).ok()?;
    stream.write_all(format!("{}\n", request).as_bytes()).ok()?;
    stream.set_read_timeout(Some(std::time::Duration::from_millis(500))).ok()?;

    let mut buf = Vec::new();
    // niri socket 不是 EOF 驱动的：数据发完后会返回 WouldBlock 而非 EOF。
    // 必须忽略 WouldBlock 错误，只关心是否读到了数据。
    let _ = stream.read_to_end(&mut buf);
    if buf.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    serde_json::from_str(&text).ok()
}
