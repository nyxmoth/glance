use serde::{Deserialize, Serialize};
use std::path::Path;

/// API Key 配置（嵌套结构）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ApiKeys {
    #[serde(default)]
    pub deepl: Option<String>,
    #[serde(default)]
    pub google: Option<String>,
    #[serde(default)]
    pub baidu: Option<String>,
    #[serde(default)]
    pub youdao: Option<String>,
    #[serde(default)]
    pub libretranslate: Option<String>,
}

/// 应用配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    /// 默认翻译源
    #[serde(default = "default_source")]
    pub source: String,

    /// 各翻译源 API Key
    #[serde(default)]
    pub api_key: ApiKeys,

    /// 选区轮询间隔（毫秒）
    #[serde(default = "default_poll_interval")]
    pub poll_interval: u64,

    /// 是否开机自启动
    #[serde(default = "default_autostart")]
    pub autostart: bool,
}

fn default_source() -> String {
    "google".to_string()
}

fn default_poll_interval() -> u64 {
    500
}

fn default_autostart() -> bool {
    false
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: default_source(),
            api_key: ApiKeys::default(),
            poll_interval: default_poll_interval(),
            autostart: default_autostart(),
        }
    }
}

/// 从 TOML 字符串解析配置
pub fn parse_config(toml_str: &str) -> Result<Config, String> {
    toml::from_str(toml_str).map_err(|e| format!("配置文件格式错误: {}", e))
}

/// 从文件加载配置，缺失字段使用默认值
pub fn load_config(path: &Path) -> Result<Config, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("无法读取配置文件 {}: {}", path.display(), e))?;
    parse_config(&content)
}

/// 确保配置文件存在，不存在则生成含默认值和注释的配置文件
pub fn ensure_config(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建配置目录 {}: {}", parent.display(), e))?;
    }
    let default_toml = generate_default_config();
    std::fs::write(path, &default_toml)
        .map_err(|e| format!("无法写入配置文件 {}: {}", path.display(), e))?;
    Ok(())
}

/// 生成含注释的默认配置文件内容
fn generate_default_config() -> String {
    r#"# Glance 划词翻译工具配置文件

# 默认翻译源
# 可选值: google, deepl, baidu, youdao, libretranslate
source = "google"

# 各翻译源 API Key（按需填写）
[api_key]
# deepl = "your-deepl-api-key"
# google = ""
# baidu = "your-baidu-api-key"
# youdao = "your-youdao-api-key"
# libretranslate = "your-libretranslate-api-key"

# 选区轮询间隔（毫秒），值越小响应越快但占用更多 CPU
poll_interval = 500

# 是否开机自启动
autostart = false
"#.to_string()
}

/// 获取默认配置文件路径
pub fn default_config_path() -> std::path::PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".config/glance/config.toml")
    } else {
        std::path::PathBuf::from(".config/glance/config.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    // ========== 切片 1: Config 数据结构和 TOML 反序列化 ==========

    #[test]
    fn test_parse_full_toml() {
        let toml_str = r#"
source = "deepl"
poll_interval = 1000
autostart = true

[api_key]
deepl = "my-secret-key"
google = ""
"#;
        let config = parse_config(toml_str).expect("完整的 TOML 应能正确解析");
        assert_eq!(config.source, "deepl");
        assert_eq!(config.poll_interval, 1000);
        assert!(config.autostart);
        assert_eq!(config.api_key.deepl.as_deref(), Some("my-secret-key"));
        assert_eq!(config.api_key.google.as_deref(), Some(""));
    }

    #[test]
    fn test_default_source_is_google() {
        let config = Config::default();
        assert_eq!(config.source, "google");
    }

    // ========== 切片 2: 缺失字段使用默认值 ==========

    #[test]
    fn test_empty_toml_uses_all_defaults() {
        let config = parse_config("").expect("空 TOML 应能解析");
        assert_eq!(config.source, "google");
        assert_eq!(config.poll_interval, 500);
        assert!(!config.autostart);
        assert_eq!(config.api_key.deepl, None);
    }

    #[test]
    fn test_partial_toml_uses_defaults_for_missing() {
        let toml_str = r#"
source = "libretranslate"
poll_interval = 300
"#;
        let config = parse_config(toml_str).expect("部分字段 TOML 应能解析");
        assert_eq!(config.source, "libretranslate");
        assert_eq!(config.poll_interval, 300);
        assert!(!config.autostart); // 默认值
    }

    // ========== 切片 3: 无效格式报错 ==========

    #[test]
    fn test_invalid_toml_returns_error() {
        let invalid = "this is not valid TOML {{{";
        let result = parse_config(invalid);
        assert!(result.is_err(), "非法 TOML 应返回错误");
        let err_msg = result.unwrap_err();
        assert!(
            err_msg.contains("配置文件格式错误"),
            "错误信息应包含'配置文件格式错误'，实际: {}",
            err_msg
        );
    }

    #[test]
    fn test_invalid_type_returns_error() {
        let invalid = r#"source = 123"#;
        let result = parse_config(invalid);
        assert!(result.is_err(), "类型错误应返回错误");
    }

    // ========== 切片 4: 首次运行自动生成默认配置 ==========

    #[test]
    fn test_ensure_config_creates_file_when_missing() {
        let tmp = NamedTempFile::new().unwrap();
        let path = tmp.path().to_path_buf();
        // 删除临时文件，确保路径不存在
        drop(tmp);

        assert!(!path.exists(), "测试前文件应不存在");
        ensure_config(&path).expect("应能创建配置文件");
        assert!(path.exists(), "配置文件应被创建");

        // 验证生成的文件可解析且包含默认值
        let config = load_config(&path).expect("生成的配置文件应能被加载");
        assert_eq!(config.source, "google");
        assert_eq!(config.poll_interval, 500);
        assert!(!config.autostart);

        // 验证文件包含中文注释
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("翻译源"), "配置文件应包含中文注释");
    }

    #[test]
    fn test_ensure_config_does_not_overwrite_existing() {
        let tmp = NamedTempFile::new().unwrap();
        let path = tmp.path().to_path_buf();

        // 写入自定义配置
        let custom = r#"source = "deepl""#;
        std::fs::write(&path, custom).unwrap();

        ensure_config(&path).expect("已存在的配置不应报错");
        let content = std::fs::read_to_string(&path).unwrap();
        assert_eq!(content, custom, "已存在的配置文件不应被覆盖");
    }
}
