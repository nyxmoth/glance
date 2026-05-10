//! 后台鼠标位置追踪器。
//!
//! Wayland 安全模型不允许客户端直接获取光标绝对位置。
//! 本模块通过 evdev 读取原始鼠标事件（相对位移），
//! 并在内部维护累积的绝对坐标。

use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use std::thread;

/// 鼠标位置追踪器（线程安全）。
pub struct MouseTracker {
    x: Arc<AtomicI32>,
    y: Arc<AtomicI32>,
}

impl MouseTracker {
    /// 创建并启动追踪器。
    pub fn new(initial_x: i32, initial_y: i32) -> Self {
        let x = Arc::new(AtomicI32::new(initial_x));
        let y = Arc::new(AtomicI32::new(initial_y));

        let tx = x.clone();
        let ty = y.clone();

        thread::spawn(move || {
            if let Err(e) = track_mouse_forever(tx, ty) {
                eprintln!("[glance] mouse tracker error: {e}");
            }
        });

        Self { x, y }
    }

    /// 获取当前鼠标绝对坐标。
    pub fn position(&self) -> (i32, i32) {
        (
            self.x.load(Ordering::Relaxed),
            self.y.load(Ordering::Relaxed),
        )
    }
}

/// 后台线程：持续读取所有鼠标设备的相对位移并累加。
fn track_mouse_forever(
    x: Arc<AtomicI32>,
    y: Arc<AtomicI32>,
) -> Result<(), Box<dyn std::error::Error>> {
    let devices = find_mouse_devices()?;
    if devices.is_empty() {
        return Err("no mouse devices found".into());
    }

    eprintln!(
        "[glance] mouse tracker: watching {} device(s)",
        devices.len()
    );

    let mut handles: Vec<_> = devices
        .into_iter()
        .filter_map(|(path, dev)| {
            let name = dev.name().unwrap_or("unknown").to_string();
            // 重新打开设备获取文件描述符
            match evdev::Device::open(&path) {
                Ok(d) => {
                    eprintln!("[glance]   device: {name}");
                    Some(d)
                }
                Err(e) => {
                    eprintln!("[glance]   device {name}: open failed ({e}), skipping");
                    None
                }
            }
        })
        .collect();

    if handles.is_empty() {
        return Err("no mouse devices could be opened".into());
    }

    loop {
        let mut got_event = false;
        for dev in handles.iter_mut() {
            match dev.fetch_events() {
                Ok(iter) => {
                    for event in iter {
                        use evdev::EventSummary;
                        match EventSummary::from(event) {
                            EventSummary::RelativeAxis(_, axis, val) => {
                                match axis {
                                    evdev::RelativeAxisCode::REL_X => {
                                        x.fetch_add(val, Ordering::Relaxed);
                                        got_event = true;
                                    }
                                    evdev::RelativeAxisCode::REL_Y => {
                                        y.fetch_add(val, Ordering::Relaxed);
                                        got_event = true;
                                    }
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) => {
                    if e.kind() != std::io::ErrorKind::WouldBlock {
                        eprintln!("[glance] mouse device error: {e}");
                    }
                }
            }
        }

        if !got_event {
            thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// 查找所有鼠标设备（有 REL_X 和 REL_Y 能力的设备）。
fn find_mouse_devices() -> Result<Vec<(std::path::PathBuf, evdev::Device)>, Box<dyn std::error::Error>> {
    let devices: Vec<_> = evdev::enumerate()
        .filter(|(_, dev)| {
            let supported = dev.supported_relative_axes();
            supported.map_or(false, |axes| {
                axes.contains(evdev::RelativeAxisCode::REL_X)
                    && axes.contains(evdev::RelativeAxisCode::REL_Y)
            })
        })
        .collect();
    Ok(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_mouse_devices() {
        let _devices = find_mouse_devices();
    }
}
