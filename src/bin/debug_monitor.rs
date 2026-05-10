//! 调试：验证 focused_output 在修复后工作
use gtk4::{self as gtk};
use gtk4::gdk::Display;
use gtk4::gio::prelude::ListModelExt;
use gtk4::prelude::*;

use std::io::{Read, Write as StdWrite};

fn niri_ipc(request: &str) -> Option<serde_json::Value> {
    let socket_path = std::env::var("NIRI_SOCKET").ok()?;
    let mut stream = std::os::unix::net::UnixStream::connect(&socket_path).ok()?;
    StdWrite::write_all(&mut stream, format!("{}\n", request).as_bytes()).ok()?;
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(500)))
        .ok()?;
    let mut buf = Vec::new();
    // 忽略 WouldBlock，只看 buf 内容
    let _ = stream.read_to_end(&mut buf);
    if buf.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    serde_json::from_str(&text).ok()
}

fn main() {
    let app = gtk::Application::new(None::<&str>, gtk4::gio::ApplicationFlags::FLAGS_NONE);

    app.connect_activate(|_| {
        let display = Display::default().unwrap();
        let monitors = display.monitors();

        // 测试 niri IPC
        eprintln!("=== Testing fixed niri_ipc ===");
        match niri_ipc("\"Workspaces\"") {
            Some(data) => {
                let ws_id = data
                    .get("Ok")
                    .and_then(|v| v.get("Workspaces"))
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        arr.iter()
                            .find(|ws| {
                                ws.get("is_active").and_then(|v| v.as_bool()) == Some(true)
                                    && ws.get("is_focused").and_then(|v| v.as_bool()) == Some(true)
                            })
                            .and_then(|ws| ws.get("output"))
                            .and_then(|v| v.as_str())
                            .map(String::from)
                    });
                eprintln!("  focused output = {:?}", ws_id);

                // 测试 GDK 匹配
                if let Some(ref ws_id) = ws_id {
                    for i in 0..monitors.n_items() {
                        let mon: Option<gtk4::gdk::Monitor> =
                            monitors.item(i).and_then(|o| o.downcast().ok());
                        if let Some(mon) = mon {
                            let conn = mon.connector().map(|c| c.to_string()).unwrap_or_default();
                            if conn == *ws_id {
                                let geo = mon.geometry();
                                eprintln!(
                                    "  MATCH: {} x={} y={} w={} h={}",
                                    conn,
                                    geo.x(),
                                    geo.y(),
                                    geo.width(),
                                    geo.height()
                                );
                                // 模拟 FloatButton::show 的定位
                                let margin = 16;
                                let btn_size = 36;
                                let lx = geo.width() - btn_size - margin;
                                let ly = geo.height() - btn_size - margin;
                                eprintln!(
                                    "  Button position: Left={} Top={} (on monitor {})",
                                    lx, ly, conn
                                );
                            }
                        }
                    }
                }
            }
            None => eprintln!("  FAILED: IPC returned None"),
        }

        std::process::exit(0);
    });

    app.run();
}
