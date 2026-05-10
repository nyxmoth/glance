#[cfg(feature = "gui")]
use gtk4::glib;
#[cfg(feature = "gui")]
use gtk4::prelude::*;

use crate::config::Config;
use crate::google_translate::GoogleTranslate;
#[cfg(feature = "gui")]
use crate::overlay_window::{FloatButton, TranslateCard};
use crate::selection_watcher::SelectionEvent;
use crate::translator::TranslationProvider;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// 全局 Tokio 运行时（GTK 主循环 + tokio 异步桥接）
fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to create Tokio runtime")
    })
}

/// 应用主结构体，串联选词→浮动按钮→翻译卡片→关闭的完整流程
pub struct App {
    config: Config,
    translator: Arc<dyn TranslationProvider>,
}

impl App {
    /// 从配置创建应用实例
    pub fn new(config: Config) -> Self {
        let translator: Arc<dyn TranslationProvider> = Arc::new(
            GoogleTranslate::new().expect("Failed to create translator"),
        );
        Self { config, translator }
    }

    /// 启动 GTK 主循环和选区轮询
    #[cfg(feature = "gui")]
    pub fn run(self) -> glib::ExitCode {
        let app = libadwaita::Application::new(
            Some("com.glance.translator"),
            gtk4::gio::ApplicationFlags::FLAGS_NONE,
        );

        let poll_interval = self.config.poll_interval;
        let translator = self.translator.clone();
        let api_key = self.config.api_key.google.clone();

        app.connect_activate(move |adw_app| {
            let float_btn = Rc::new(FloatButton::new(adw_app));
            let card = Rc::new(TranslateCard::new(adw_app));

            // 保存最后一次选中文本
            let selected: Rc<RefCell<Option<String>>> =
                Rc::new(RefCell::new(None));

            // ── 浮动按钮点击 → 隐藏按钮 → 显示卡片 loading → 异步翻译 ──
            let fb = float_btn.clone();
            let cd = card.clone();
            let sel = selected.clone();
            let tr = translator.clone();
            let ak = api_key.clone();

            float_btn.connect_clicked(move || {
                let text = match sel.borrow().clone() {
                    Some(v) => v,
                    None => return,
                };

                fb.hide();
                cd.show_loading(&text);
                cd.show_near_button(16);

                let tr = tr.clone();
                let cd = cd.clone();
                let ak = ak.clone();
                glib::spawn_future_local(async move {
                    let result = runtime()
                        .spawn(async move {
                            tr.translate(&text, "en", "zh-CN", ak.as_deref())
                                .await
                        })
                        .await;

                    match result {
                        Ok(Ok(translation)) => cd.show_result(&translation),
                        Ok(Err(e)) => cd.show_error(&e.to_string()),
                        Err(e) => cd.show_error(&e.to_string()),
                    }
                });
            });

            // ── 选区轮询循环 ──
            let fb = float_btn.clone();
            let cd = card.clone();
            let sel = selected.clone();

            glib::spawn_future_local(async move {
                let mut last_text: Option<String> = None;

                loop {
                    glib::timeout_future(Duration::from_millis(poll_interval)).await;

                    let output = runtime().spawn(async {
                        let result = tokio::process::Command::new("wl-paste")
                            .args(["--primary", "-n"])
                            .output()
                            .await;
                        match result {
                            Ok(o) if o.status.success() => {
                                let text = String::from_utf8_lossy(&o.stdout).to_string();
                                if text.trim().is_empty() { None } else { Some(text) }
                            }
                            _ => None,
                        }
                    }).await.unwrap_or(None);

                    let event = match (output.as_deref(), last_text.as_deref()) {
                        (Some(new), Some(old)) if new != old => {
                            last_text = output.clone();
                            SelectionEvent::Changed(output.unwrap())
                        }
                        (Some(_), None) => {
                            last_text = output.clone();
                            SelectionEvent::Changed(output.unwrap())
                        }
                        (None, Some(_)) => {
                            last_text = None;
                            SelectionEvent::Cleared
                        }
                        _ => SelectionEvent::Unchanged,
                    };

                    match event {
                        SelectionEvent::Changed(text) => {
                            cd.hide();
                            if fb.show().is_some() {
                                *sel.borrow_mut() = Some(text);
                            }
                        }
                        SelectionEvent::Cleared => {
                            fb.hide();
                            cd.hide();
                            *sel.borrow_mut() = None;
                        }
                        SelectionEvent::Unchanged => {}
                    }
                }
            });
        });

        app.run()
    }
}
