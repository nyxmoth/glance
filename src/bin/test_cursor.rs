use gtk4::gdk::Display;
use gtk4::gio::prelude::ListModelExt;
use gtk4::prelude::*;
use gtk4::{self as gtk};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

fn main() {
    let app = gtk::Application::new(None::<&str>, gtk4::gio::ApplicationFlags::FLAGS_NONE);

    app.connect_activate(|app| {
        let display = Display::default().unwrap();
        let monitors = display.monitors();

        for i in 0..monitors.n_items() {
            let mon: Option<gtk4::gdk::Monitor> = monitors.item(i).and_then(|o| o.downcast().ok());
            if let Some(mon) = mon {
                let geo = mon.geometry();
                let conn = mon.connector().map(|c| c.to_string()).unwrap_or_default();
                eprintln!(
                    "MONITOR {i}: {conn} x={} y={} w={} h={}",
                    geo.x(), geo.y(), geo.width(), geo.height()
                );
            }
        }

        for i in 0..monitors.n_items() {
            let mon: Option<gtk4::gdk::Monitor> = monitors.item(i).and_then(|o| o.downcast().ok());
            if let Some(mon) = mon {
                let conn = mon.connector().map(|c| c.to_string()).unwrap_or_default();

                let win = gtk::ApplicationWindow::new(app);
                win.init_layer_shell();
                win.set_layer(Layer::Overlay);
                // Try OnDemand instead of None!
                win.set_keyboard_mode(KeyboardMode::OnDemand);
                win.set_monitor(Some(&mon));
                for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
                    win.set_anchor(edge, true);
                }
                // Instead of opacity 0, use CSS for transparency
                let provider = gtk::CssProvider::new();
                provider.load_from_data("* { background: transparent; }");
                if let Some(d) = Display::default() {
                    gtk::style_context_add_provider_for_display(
                        &d, &provider,
                        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                }

                let motion = gtk::EventControllerMotion::new();
                let c = conn.clone();
                motion.connect_enter(move |_m, x, y| {
                    eprintln!("ENTER mon={c}: x={x:.0} y={y:.0}");
                });
                let c2 = conn.clone();
                motion.connect_motion(move |_m, x, y| {
                    eprintln!("MOTION mon={c2}: x={x:.0} y={y:.0}");
                });
                win.add_controller(motion);
                win.set_visible(true);
                win.present();
            }
        }
    });

    let _ = app.run_with_args::<&str>(&[]);
}
