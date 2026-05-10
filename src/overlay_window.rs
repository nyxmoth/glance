use gtk4::gdk::{Display, Monitor};
use gtk4::gio::prelude::ListModelExt;
use gtk4::prelude::*;
use gtk4::{self as gtk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use crate::output_locator;

/// 圆形浮动按钮的直径（像素）
const FLOAT_BUTTON_SIZE: i32 = 36;

/// 翻译卡片最大宽度（像素）
const CARD_MAX_WIDTH: i32 = 400;

// ── FloatButton ──────────────────────────────────────────────

/// 鼠标光标附近出现的圆形浮动按钮，点击触发翻译
pub struct FloatButton {
    window: gtk::ApplicationWindow,
    button: gtk::Button,
}

impl FloatButton {
    /// 创建浮动按钮并绑定到 `app`
    pub fn new(app: &libadwaita::Application) -> Self {
        let window = gtk::ApplicationWindow::new(app);

        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            window.set_anchor(edge, false);
        }

        let button = gtk::Button::with_label("T");
        button.add_css_class("float-button");
        button.set_width_request(FLOAT_BUTTON_SIZE);
        button.set_height_request(FLOAT_BUTTON_SIZE);
        button.set_halign(gtk::Align::Center);
        button.set_valign(gtk::Align::Center);

        window.set_child(Some(&button));
        window.set_default_size(FLOAT_BUTTON_SIZE, FLOAT_BUTTON_SIZE);

        Self { window, button }
    }

    /// 在焦点屏幕的右下角显示浮动按钮。
    /// 返回 (global_x, global_y) 用于后续定位翻译卡片。
    pub fn show(&self) -> Option<(i32, i32)> {
        let (conn, geo) = output_locator::focused_output()?;

        // 找到对应的 GDK Monitor 并设置
        let display = Display::default()?;
        let monitors = display.monitors();
        for i in 0..monitors.n_items() {
            let mon: Option<Monitor> = monitors.item(i).and_then(|o| o.downcast().ok());
            if let Some(mon) = mon {
                if mon.connector().map(|c| c.to_string()) == Some(conn.to_string()) {
                    self.window.set_monitor(Some(&mon));

                    // 定位到右下角（留出边距）
                    let margin = 16;
                    let lx = geo.w - FLOAT_BUTTON_SIZE - margin;
                    let ly = geo.h - FLOAT_BUTTON_SIZE - margin;

                    self.window.set_margin(Edge::Left, lx);
                    self.window.set_margin(Edge::Top, ly);
                    self.window.set_visible(true);
                    self.window.present();

                    // 返回全局坐标（用于翻译卡片定位）
                    let gx = geo.x + lx;
                    let gy = geo.y + ly;
                    return Some((gx, gy));
                }
            }
        }
        None
    }

    /// 隐藏浮动按钮
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// 注册点击回调
    pub fn connect_clicked<F: Fn() + 'static>(&self, f: F) {
        self.button.connect_clicked(move |_| f());
    }
}

// ── TranslateCard ────────────────────────────────────────────

/// 翻译结果卡片，包含结果文本 + 关闭按钮
pub struct TranslateCard {
    window: gtk::ApplicationWindow,
    label: gtk::Label,
    status_label: gtk::Label,
}

impl TranslateCard {
    /// 创建翻译卡片并绑定到 `app`
    pub fn new(app: &libadwaita::Application) -> Self {
        let window = gtk::ApplicationWindow::new(app);

        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_keyboard_mode(KeyboardMode::None);
        for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
            window.set_anchor(edge, false);
        }

        let clamp = libadwaita::Clamp::new();
        clamp.set_maximum_size(CARD_MAX_WIDTH);

        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 6);
        vbox.set_margin_start(8);
        vbox.set_margin_end(8);
        vbox.set_margin_top(8);
        vbox.set_margin_bottom(8);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        header.set_halign(gtk::Align::End);

        let close_btn = gtk::Button::with_label("✕");
        close_btn.add_css_class("circular");
        close_btn.set_valign(gtk::Align::Start);

        let weak_win = glib::WeakRef::new();
        weak_win.set(Some(&window));
        close_btn.connect_clicked(move |_| {
            if let Some(w) = weak_win.upgrade() {
                w.set_visible(false);
            }
        });

        header.append(&close_btn);

        let status_label = gtk::Label::new(None);
        status_label.set_wrap(true);
        status_label.set_xalign(0.0);
        status_label.add_css_class("translation-status");

        let label = gtk::Label::new(None);
        label.set_wrap(true);
        label.set_xalign(0.0);
        label.add_css_class("translation-result");

        vbox.append(&header);
        vbox.append(&status_label);
        vbox.append(&label);

        clamp.set_child(Some(&vbox));
        window.set_child(Some(&clamp));

        let provider = gtk::CssProvider::new();
        provider.load_from_data(CSS);
        if let Some(display) = Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        Self { window, label, status_label }
    }

    /// 在指定全局坐标位置显示卡片（相对于 FloatButton 下方）
    pub fn show_at(&self, _gx: i32, _gy: i32) {
        // 卡片直接显示在 FloatButton 上方，通过同样的 monitor 定位
        // FloatButton 在右下角，卡片在其上方
        // 由于 show() 已经设置了正确的 monitor，这里只需要调整 margin
        self.window.present();
        self.window.set_visible(true);
    }

    /// 在焦点屏幕的右下角显示（FloatButton 上方）
    pub fn show_near_button(&self, button_margin: i32) {
        let (conn, geo) = match output_locator::focused_output() {
            Some(v) => v,
            None => return,
        };

        let display = Display::default();
        if let Some(display) = display {
            let monitors = display.monitors();
            for i in 0..monitors.n_items() {
                let mon: Option<Monitor> = monitors.item(i).and_then(|o| o.downcast().ok());
                if let Some(mon) = mon {
                    if mon.connector().map(|c| c.to_string()) == Some(conn.to_string()) {
                        self.window.set_monitor(Some(&mon));

                        // 在 FloatButton 上方
                        let margin = 16;
                        let lx = geo.w - CARD_MAX_WIDTH - margin;
                        let ly = geo.h - FLOAT_BUTTON_SIZE - margin - 8
                            - 100; // 卡片高度估算

                        self.window.set_margin(Edge::Left, lx.max(margin));
                        self.window.set_margin(Edge::Top, ly.max(margin));
                        break;
                    }
                }
            }
        }

        self.window.present();
        self.window.set_visible(true);
    }

    /// 隐藏卡片
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// 显示加载状态
    pub fn show_loading(&self, text: &str) {
        self.status_label.set_label(&format!("翻译中: {}…", text));
        self.status_label.remove_css_class("translation-error");
        self.label.set_label("");
    }

    /// 显示翻译成功结果
    pub fn show_result(&self, translation: &str) {
        self.status_label.set_label("");
        self.label.set_label(translation);
    }

    /// 显示翻译错误
    pub fn show_error(&self, error: &str) {
        self.status_label.set_label(&format!("错误: {}", error));
        self.status_label.add_css_class("translation-error");
        self.label.set_label("");
    }
}

const CSS: &str = r#"
.float-button {
    border-radius: 50%;
    font-weight: bold;
    opacity: 0.85;
}
window {
    background-color: @theme_bg_color;
    border-radius: 8px;
    border: 1px solid @borders;
}
.translation-result {
    font-size: 14px;
}
.translation-status {
    font-size: 12px;
    color: @insensitive_fg_color;
}
.translation-error {
    color: @error_color;
}
"#;
