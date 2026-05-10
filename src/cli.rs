use clap::Parser;

/// Glance — Wayland 下的极简英→中划词翻译工具
#[derive(Parser, Debug)]
#[command(name = "glance", about = "Wayland 下的极简英→中划词翻译工具")]
pub struct Cli {
    /// 安装 systemd user service（开机自启动）
    #[arg(long)]
    pub install: bool,

    /// 卸载 systemd user service
    #[arg(long)]
    pub uninstall: bool,
}

/// 解析 CLI 参数
pub fn parse_cli() -> Cli {
    Cli::parse()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn test_install_flag_accepted() {
        let cli = Cli::try_parse_from(["glance", "--install"]);
        assert!(cli.is_ok(), "--install 参数应被接受");
        let cli = cli.unwrap();
        assert!(cli.install);
        assert!(!cli.uninstall);
    }

    #[test]
    fn test_uninstall_flag_accepted() {
        let cli = Cli::try_parse_from(["glance", "--uninstall"]);
        assert!(cli.is_ok(), "--uninstall 参数应被接受");
        let cli = cli.unwrap();
        assert!(cli.uninstall);
        assert!(!cli.install);
    }

    #[test]
    fn test_no_flags_defaults() {
        let cli = Cli::try_parse_from(["glance"]).unwrap();
        assert!(!cli.install);
        assert!(!cli.uninstall);
    }
}
