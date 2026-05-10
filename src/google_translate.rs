use crate::translator::{TranslateError, TranslationProvider};
use async_trait::async_trait;
use std::time::Duration;

const DEFAULT_BASE_URL: &str =
    "https://translate.googleapis.com/translate_a/single";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// Google Translate 翻译适配器
pub struct GoogleTranslate {
    client: reqwest::Client,
    base_url: String,
}

impl GoogleTranslate {
    /// 创建使用默认配置的 Google Translate 适配器
    ///
    /// reqwest 客户端自动读取 HTTP_PROXY / HTTPS_PROXY 环境变量
    pub fn new() -> Result<Self, TranslateError> {
        Self::build(DEFAULT_BASE_URL, DEFAULT_TIMEOUT)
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
            base_url: base_url.to_string(),
        })
    }

    /// 解析 Google Translate API 的 JSON 响应，提取翻译文本
    fn parse_response(body: &serde_json::Value) -> Result<String, TranslateError> {
        let segments = body
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|first| first.as_array())
            .ok_or_else(|| TranslateError::ApiError {
                code: 200,
                message: "Unexpected response format".to_string(),
            })?;

        let mut result = String::new();
        for segment in segments {
            if let Some(text) = segment
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|v| v.as_str())
            {
                result.push_str(text);
            }
        }

        Ok(result)
    }
}

#[async_trait]
impl TranslationProvider for GoogleTranslate {
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        _api_key: Option<&str>,
    ) -> Result<String, TranslateError> {
        if text.trim().is_empty() {
            return Err(TranslateError::InvalidInput(
                "Text must not be empty".to_string(),
            ));
        }

        let response = self
            .client
            .get(&self.base_url)
            .query(&[
                ("client", "gtx"),
                ("sl", source_lang),
                ("tl", target_lang),
                ("dt", "t"),
                ("q", text),
            ])
            .send()
            .await
            .map_err(|e| {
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

        let body: serde_json::Value = response
            .json()
            .await
            .map_err(|e| TranslateError::NetworkError(e.to_string()))?;

        Self::parse_response(&body)
    }

    fn name(&self) -> &str {
        "google"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn mock_base_url(server: &MockServer) -> String {
        format!("{}/translate_a/single", server.uri())
    }

    // ==================== 正常翻译 ====================

    #[tokio::test]
    async fn test_successful_translation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/translate_a/single"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                [["你好世界", "hello world"]]
            ])))
            .mount(&server)
            .await;

        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello world", "en", "zh-CN", None).await;
        assert!(result.is_ok(), "Expected Ok, got Err: {:?}", result);
        assert_eq!(result.unwrap(), "你好世界");
    }

    #[tokio::test]
    async fn test_multi_segment_translation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/translate_a/single"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!([
                [
                    ["你好", "hello"],
                    [" 世界", " world"]
                ]
            ])))
            .mount(&server)
            .await;

        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello world", "en", "zh-CN", None).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好 世界");
    }

    // ==================== 网络超时 ====================

    #[tokio::test]
    async fn test_timeout_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/translate_a/single"))
            .respond_with(
                ResponseTemplate::new(200).set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;

        let t = GoogleTranslate::with_config(
            &mock_base_url(&server),
            Duration::from_millis(100),
        )
        .unwrap();
        let result = t.translate("hello", "en", "zh-CN", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::TimeoutError => {}
            other => panic!("Expected TimeoutError, got {:?}", other),
        }
    }

    // ==================== API 错误码 ====================

    #[tokio::test]
    async fn test_api_error_429() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/translate_a/single"))
            .respond_with(ResponseTemplate::new(429))
            .mount(&server)
            .await;

        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh-CN", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 429),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_api_error_500() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/translate_a/single"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh-CN", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 500),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== 空文本输入 ====================

    #[tokio::test]
    async fn test_empty_text_returns_error() {
        let server = MockServer::start().await;
        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("", "en", "zh-CN", None).await;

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
        let t =
            GoogleTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("   ", "en", "zh-CN", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== name() ====================

    #[test]
    fn test_provider_name() {
        let t = GoogleTranslate::new().unwrap();
        assert_eq!(t.name(), "google");
    }

    // ==================== parse_response 单元测试 ====================

    #[test]
    fn test_parse_response_extracts_text() {
        let body = json!([
            [["你好世界", "hello world"]]
        ]);
        let result = GoogleTranslate::parse_response(&body);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好世界");
    }

    #[test]
    fn test_parse_response_multi_segment() {
        let body = json!([
            [
                ["你好", "hello"],
                [" 世界", " world"]
            ]
        ]);
        let result = GoogleTranslate::parse_response(&body);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好 世界");
    }

    #[test]
    fn test_parse_response_malformed_returns_error() {
        let body = json!("not an array");
        let result = GoogleTranslate::parse_response(&body);
        assert!(result.is_err());
    }
}
