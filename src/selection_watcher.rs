use async_trait::async_trait;
use std::time::Duration;
use thiserror::Error;

/// 选区获取错误类型
#[derive(Error, Debug, PartialEq)]
pub enum SelectionError {
    /// wl-paste 命令执行失败
    #[error("wl-paste 命令执行失败: {0}")]
    CommandFailed(String),
    /// IO 错误
    #[error("IO 错误: {0}")]
    IoError(String),
}

/// 选区变化事件
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionEvent {
    /// 检测到新的选中文本
    Changed(String),
    /// 选区被清除
    Cleared,
    /// 选区内容未变化
    Unchanged,
}

/// 选区获取抽象接口，用于解耦真实实现与测试 mock
#[async_trait]
pub trait SelectionProvider: Send + Sync {
    /// 获取当前选区文本，无选区时返回 Ok(None)
    async fn get_selection(&self) -> Result<Option<String>, SelectionError>;
}

/// 通过 `wl-paste --primary` 获取 Wayland PRIMARY 选区
pub struct WlPasteProvider;

#[async_trait]
impl SelectionProvider for WlPasteProvider {
    async fn get_selection(&self) -> Result<Option<String>, SelectionError> {
        let output = tokio::process::Command::new("wl-paste")
            .args(["--primary", "-n"])
            .output()
            .await
            .map_err(|e| SelectionError::IoError(e.to_string()))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // wl-paste returns non-zero when no selection exists
            if stderr.is_empty() {
                return Ok(None);
            }
            return Err(SelectionError::CommandFailed(stderr.to_string()));
        }

        let text = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(if text.is_empty() { None } else { Some(text) })
    }
}

/// 测试用 mock 选区提供者，按调用顺序依次返回预设值
pub struct MockSelectionProvider {
    responses: std::sync::Mutex<Vec<Result<Option<String>, SelectionError>>>,
}

impl MockSelectionProvider {
    /// 创建 mock，`responses` 按顺序对应每次 `get_selection` 调用的返回值
    pub fn new(responses: Vec<Result<Option<String>, SelectionError>>) -> Self {
        // Reverse so we can pop from end in O(1) while preserving call order
        let mut rev = responses;
        rev.reverse();
        Self {
            responses: std::sync::Mutex::new(rev),
        }
    }
}

#[async_trait]
impl SelectionProvider for MockSelectionProvider {
    async fn get_selection(&self) -> Result<Option<String>, SelectionError> {
        self.responses
            .lock()
            .unwrap()
            .pop()
            .unwrap_or(Ok(None))
    }
}

/// 选区变化监听器，轮询 provider 并去重
pub struct SelectionWatcher<P: SelectionProvider> {
    provider: P,
    last_text: Option<String>,
    poll_interval: Duration,
}

impl<P: SelectionProvider> SelectionWatcher<P> {
    /// 创建监听器
    pub fn new(provider: P, poll_interval: Duration) -> Self {
        Self {
            provider,
            last_text: None,
            poll_interval,
        }
    }

    /// 返回当前轮询间隔
    pub fn poll_interval(&self) -> Duration {
        self.poll_interval
    }

    /// 执行一次轮询：获取选区 → 过滤空白 → 去重比较 → 返回事件
    pub async fn poll(&mut self) -> Result<SelectionEvent, SelectionError> {
        let selection = self.provider.get_selection().await?;

        match selection {
            Some(text) if text.trim().is_empty() => Ok(SelectionEvent::Unchanged),
            Some(text) if self.last_text.as_deref() == Some(text.as_str()) => {
                Ok(SelectionEvent::Unchanged)
            }
            Some(text) => {
                self.last_text = Some(text.clone());
                Ok(SelectionEvent::Changed(text))
            }
            None => {
                if self.last_text.is_some() {
                    self.last_text = None;
                    Ok(SelectionEvent::Cleared)
                } else {
                    Ok(SelectionEvent::Unchanged)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::time::Duration;

    fn some_text(s: &str) -> Result<Option<String>, SelectionError> {
        Ok(Some(s.to_string()))
    }
    fn none_selection() -> Result<Option<String>, SelectionError> {
        Ok(None)
    }

    #[tokio::test]
    async fn test_new_selection_triggers_changed() {
        let mock = MockSelectionProvider::new(vec![some_text("hello")]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let event = watcher.poll().await.unwrap();
        assert_eq!(event, SelectionEvent::Changed("hello".to_string()));
    }

    #[tokio::test]
    async fn test_same_selection_triggers_unchanged() {
        let mock = MockSelectionProvider::new(vec![some_text("hello"), some_text("hello")]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let first = watcher.poll().await.unwrap();
        assert_eq!(first, SelectionEvent::Changed("hello".to_string()));

        let second = watcher.poll().await.unwrap();
        assert_eq!(second, SelectionEvent::Unchanged);
    }

    #[tokio::test]
    async fn test_empty_text_triggers_unchanged() {
        let mock = MockSelectionProvider::new(vec![some_text(""), some_text("   ")]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        assert_eq!(
            watcher.poll().await.unwrap(),
            SelectionEvent::Unchanged,
            "空文本应返回 Unchanged"
        );
        assert_eq!(
            watcher.poll().await.unwrap(),
            SelectionEvent::Unchanged,
            "纯空白文本应返回 Unchanged"
        );
    }

    #[tokio::test]
    async fn test_whitespace_does_not_update_last_text() {
        // 先设置 last_text = "hello"，然后用空白轮询，再传 "hello" 应 Unchanged
        let mock = MockSelectionProvider::new(vec![
            some_text("hello"),
            some_text("  "),
            some_text("hello"),
        ]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let _ = watcher.poll().await; // Changed("hello")
        let _ = watcher.poll().await; // Unchanged (whitespace, last_text unchanged)
        let event = watcher.poll().await.unwrap();
        assert_eq!(
            event, SelectionEvent::Unchanged,
            "空白轮询后 last_text 应保持不变，相同文本仍应 Unchanged"
        );
    }

    #[tokio::test]
    async fn test_selection_cleared() {
        let mock = MockSelectionProvider::new(vec![some_text("hello"), none_selection()]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let _ = watcher.poll().await; // Changed("hello")
        let event = watcher.poll().await.unwrap();
        assert_eq!(event, SelectionEvent::Cleared);
    }

    #[tokio::test]
    async fn test_cleared_when_no_prior_selection_is_unchanged() {
        let mock = MockSelectionProvider::new(vec![none_selection()]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let event = watcher.poll().await.unwrap();
        assert_eq!(event, SelectionEvent::Unchanged);
    }

    #[tokio::test]
    async fn test_poll_interval_from_config() {
        let config = Config {
            poll_interval: 300,
            ..Default::default()
        };
        let mock = MockSelectionProvider::new(vec![]);
        let watcher =
            SelectionWatcher::new(mock, Duration::from_millis(config.poll_interval));

        assert_eq!(watcher.poll_interval(), Duration::from_millis(300));
    }

    #[tokio::test]
    async fn test_different_selections_trigger_changed() {
        let mock = MockSelectionProvider::new(vec![
            some_text("hello"),
            some_text("world"),
            some_text("hello"),
        ]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        assert_eq!(
            watcher.poll().await.unwrap(),
            SelectionEvent::Changed("hello".to_string())
        );
        assert_eq!(
            watcher.poll().await.unwrap(),
            SelectionEvent::Changed("world".to_string())
        );
        assert_eq!(
            watcher.poll().await.unwrap(),
            SelectionEvent::Changed("hello".to_string())
        );
    }

    #[tokio::test]
    async fn test_error_propagates() {
        let mock = MockSelectionProvider::new(vec![Err(SelectionError::CommandFailed(
            "wl-paste crashed".to_string(),
        ))]);
        let mut watcher = SelectionWatcher::new(mock, Duration::from_millis(500));

        let result = watcher.poll().await;
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, SelectionError::CommandFailed(_)));
    }
}
