use crate::translator::{TranslateError, TranslationProvider};
use async_trait::async_trait;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://libretranslate.com";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// LibreTranslate 翻译适配器
///
/// 支持官方实例和自建实例，API Key 可选传入。
pub struct LibreTranslate {
    client: reqwest::Client,
    base_url: String,
}

impl LibreTranslate {
    /// 创建使用默认 URL 的 LibreTranslate 适配器
    ///
    /// 默认指向 <https://libretranslate.com>，reqwest 客户端自动读取代理环境变量。
    pub fn new() -> Result<Self, TranslateError> {
        Self::build(DEFAULT_BASE_URL, DEFAULT_TIMEOUT)
    }

    /// 使用自定义 base_url 创建适配器（支持自建实例）
    pub fn with_url(base_url: &str) -> Result<Self, TranslateError> {
        Self::build(base_url, DEFAULT_TIMEOUT)
    }

    /// 使用自定义 base_url 和 timeout 构建（供测试使用）
    #[cfg(test)]
    fn with_config(base_url: &str, timeout: Duration) -> Result<Self, TranslateError> {
        Self::build(base_url, timeout)
    }

    fn build(base_url: &str, timeout: Duration) -> Result<Self, TranslateError> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| TranslateError::NetworkError(e.to_string()))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }
}

#[async_trait]
impl TranslationProvider for LibreTranslate {
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        api_key: Option<&str>,
    ) -> Result<String, TranslateError> {
        if text.trim().is_empty() {
            return Err(TranslateError::InvalidInput(
                "Text must not be empty".to_string(),
            ));
        }

        let mut body = serde_json::json!({
            "q": text,
            "source": source_lang,
            "target": target_lang,
            "format": "text",
        });
        if let Some(key) = api_key {
            body["api_key"] = serde_json::Value::String(key.to_string());
        }

        let url = format!("{}/translate", self.base_url);
        let response = self.client.post(&url).json(&body).send().await.map_err(|e| {
            if e.is_timeout() {
                TranslateError::TimeoutError
            } else {
                TranslateError::NetworkError(e.to_string())
            }
        })?;

        let status = response.status();
        if !status.is_success() {
            return Err(TranslateError::ApiError {
                code: status.as_u16(),
                message: status
                    .canonical_reason()
                    .unwrap_or("Unknown error")
                    .to_string(),
            });
        }

        let resp_body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| TranslateError::NetworkError(e.to_string()))?;

        resp_body
            .get("translatedText")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| TranslateError::ApiError {
                code: 200,
                message: "Missing translatedText in response".to_string(),
            })
    }

    fn name(&self) -> &str {
        "libretranslate"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    // ==================== 正常翻译 ====================

    #[tokio::test]
    async fn test_successful_translation() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .and(body_json(json!({
                "q": "hello",
                "source": "en",
                "target": "zh",
                "format": "text",
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "translatedText": "你好"
            })))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_ok(), "Expected Ok, got Err: {:?}", result);
        assert_eq!(result.unwrap(), "你好");
    }

    #[tokio::test]
    async fn test_translation_with_api_key() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .and(body_json(json!({
                "q": "hello",
                "source": "en",
                "target": "zh",
                "format": "text",
                "api_key": "test-key-123",
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "translatedText": "你好"
            })))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", Some("test-key-123")).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好");
    }

    #[tokio::test]
    async fn test_long_text_translation() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "translatedText": "这是一段较长的翻译结果"
            })))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("This is a longer text for translation", "en", "zh", None)
            .await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "这是一段较长的翻译结果");
    }

    // ==================== 连接失败 ====================

    #[tokio::test]
    async fn test_connection_failure() {
        let t = LibreTranslate::with_config("http://127.0.0.1:1", DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::NetworkError(_) => {}
            other => panic!("Expected NetworkError, got {:?}", other),
        }
    }

    // ==================== API 错误码 ====================

    #[tokio::test]
    async fn test_api_error_400() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": "Invalid language code"
            })))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "invalid", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 400),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_api_error_403() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 403),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== 超时 ====================

    #[tokio::test]
    async fn test_timeout_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .respond_with(
                ResponseTemplate::new(200).set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;

        let t =
            LibreTranslate::with_config(&server.uri(), Duration::from_millis(100)).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::TimeoutError => {}
            other => panic!("Expected TimeoutError, got {:?}", other),
        }
    }

    // ==================== 空文本输入 ====================

    #[tokio::test]
    async fn test_empty_text_returns_error() {
        let server = MockServer::start().await;
        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.to_lowercase().contains("empty"),
                    "Error message should mention 'empty': {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_whitespace_only_text_returns_error() {
        let server = MockServer::start().await;
        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("   ", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== 响应格式异常 ====================

    #[tokio::test]
    async fn test_missing_translated_text_in_response() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "somethingElse": "value"
            })))
            .mount(&server)
            .await;

        let t = LibreTranslate::with_config(&server.uri(), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, message } => {
                assert_eq!(code, 200);
                assert!(message.contains("translatedText"));
            }
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== name() ====================

    #[test]
    fn test_provider_name() {
        let t = LibreTranslate::new().unwrap();
        assert_eq!(t.name(), "libretranslate");
    }

    // ==================== URL 处理 ====================

    #[test]
    fn test_with_url_strips_trailing_slash() {
        let t = LibreTranslate::with_url("https://example.com/").unwrap();
        assert_eq!(t.base_url, "https://example.com");
    }
}
