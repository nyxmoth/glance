pub mod app;
pub mod baidu_translate;
pub mod cli;
pub mod config;
pub mod deepl_translate;
pub mod google_translate;
pub mod libretranslate;
pub mod output_locator;
pub mod selection_watcher;
pub mod translator;
pub mod youdao_translate;

#[cfg(feature = "gui")]
pub mod overlay_window;

use cli::parse_cli;
use config::default_config_path;
use std::io;
use std::path::PathBuf;

/// systemd user service 文件名
const SERVICE_NAME: &str = "glance.service";

/// 获取 systemd user service 文件路径
fn service_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home)
        .join(".config/systemd/user")
        .join(SERVICE_NAME)
}

/// 获取 glance 可执行文件路径
fn glance_bin_path() -> io::Result<PathBuf> {
    std::env::current_exe()
}

/// 生成 systemd service 文件内容
fn generate_service_content(bin_path: &std::path::Path) -> String {
    format!(
        r#"[Unit]
Description=Glance — Wayland 划词翻译工具
After=graphical-session.target

[Service]
Type=simple
ExecStart={} --no-daemon
Restart=on-failure
RestartSec=5

# Wayland 环境变量
Environment=DISPLAY=:0
Environment=WAYLAND_DISPLAY=wayland-1
Environment=XDG_SESSION_TYPE=wayland

# 代理支持（按需启用）
# Environment=HTTP_PROXY=http://127.0.0.1:7897
# Environment=HTTPS_PROXY=http://127.0.0.1:7897

[Install]
WantedBy=graphical-session.target
"#,
        bin_path.display()
    )
}

/// 安装 systemd user service
fn install_service() -> io::Result<()> {
    let service_file = service_path();
    let bin_path = glance_bin_path()?;

    if let Some(parent) = service_file.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let content = generate_service_content(&bin_path);
    std::fs::write(&service_file, &content)?;
    println!("已写入 service 文件: {}", service_file.display());

    let status = std::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status()?;
    if !status.success() {
        eprintln!("警告: daemon-reload 失败");
    }

    let status = std::process::Command::new("systemctl")
        .args(["--user", "enable", "--now", SERVICE_NAME])
        .status()?;
    if status.success() {
        println!("已启用并启动 glance service");
    } else {
        eprintln!("警告: enable --now 失败");
    }

    Ok(())
}

/// 卸载 systemd user service
fn uninstall_service() -> io::Result<()> {
    let service_file = service_path();

    let _ = std::process::Command::new("systemctl")
        .args(["--user", "disable", "--now", SERVICE_NAME])
        .status();

    if service_file.exists() {
        std::fs::remove_file(&service_file)?;
        println!("已删除 service 文件: {}", service_file.display());
    } else {
        println!("service 文件不存在，无需删除");
    }

    let _ = std::process::Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status();

    Ok(())
}

fn main() {
    let cli = parse_cli();

    if cli.install {
        if let Err(e) = install_service() {
            eprintln!("安装失败: {}", e);
            std::process::exit(1);
        }
        return;
    }

    if cli.uninstall {
        if let Err(e) = uninstall_service() {
            eprintln!("卸载失败: {}", e);
            std::process::exit(1);
        }
        return;
    }

    let config_path = default_config_path();
    config::ensure_config(&config_path)
        .unwrap_or_else(|e| eprintln!("配置初始化失败: {}", e));

    let cfg = config::load_config(&config_path).unwrap_or_else(|e| {
        eprintln!("加载配置失败，使用默认值: {}", e);
        config::Config::default()
    });

    #[cfg(feature = "gui")]
    {
        let app = app::App::new(cfg);
        app.run();
    }

    #[cfg(not(feature = "gui"))]
    {
        let _ = cfg;
        eprintln!("GUI support not compiled. Rebuild with --features gui.");
    }
}
