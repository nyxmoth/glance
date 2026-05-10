use async_trait::async_trait;

/// 翻译过程中可能出现的错误
#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    #[error("Network error: {0}")]
    NetworkError(String),

    #[error("API error (code {code}): {message}")]
    ApiError { code: u16, message: String },

    #[error("Request timeout")]
    TimeoutError,

    #[error("Invalid input: {0}")]
    InvalidInput(String),
}

/// 翻译服务提供者的通用接口
#[async_trait]
pub trait TranslationProvider: Send + Sync {
    /// 翻译文本
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        api_key: Option<&str>,
    ) -> Result<String, TranslateError>;

    /// 返回提供者名称
    fn name(&self) -> &str;
}
