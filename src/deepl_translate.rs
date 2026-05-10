use crate::translator::{TranslateError, TranslationProvider};
use async_trait::async_trait;
use std::time::Duration;

const FREE_API_URL: &str = "https://api-free.deepl.com/v2/translate";
const PRO_API_URL: &str = "https://api.deepl.com/v2/translate";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// DeepL 翻译适配器
///
/// 支持免费版 (`api-free.deepl.com`) 和付费版 (`api.deepl.com`) 端点。
/// 认证通过 `Authorization: DeepL-Auth-Key {key}` header 完成。
pub struct DeepLTranslate {
    client: reqwest::Client,
    base_url: String,
}

impl DeepLTranslate {
    /// 创建使用免费版端点的 DeepL 适配器
    pub fn new() -> Result<Self, TranslateError> {
        Self::build(FREE_API_URL, DEFAULT_TIMEOUT)
    }

    /// 创建使用付费版端点的 DeepL 适配器
    pub fn new_pro() -> Result<Self, TranslateError> {
        Self::build(PRO_API_URL, DEFAULT_TIMEOUT)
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

    /// 解析 DeepL API 的 JSON 响应，提取翻译文本
    fn parse_response(body: &serde_json::Value) -> Result<String, TranslateError> {
        let text = body
            .get("translations")
            .and_then(|t| t.get(0))
            .and_then(|t| t.get("text"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| TranslateError::ApiError {
                code: 200,
                message: "Unexpected response format".to_string(),
            })?;

        Ok(text.to_string())
    }
}

#[async_trait]
impl TranslationProvider for DeepLTranslate {
    async fn translate(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
        api_key: Option<&str>,
    ) -> Result<String, TranslateError> {
        let api_key = api_key.ok_or_else(|| {
            TranslateError::InvalidInput("DeepL API key is required".to_string())
        })?;

        if text.trim().is_empty() {
            return Err(TranslateError::InvalidInput(
                "Text must not be empty".to_string(),
            ));
        }

        let response = self
            .client
            .post(&self.base_url)
            .header("Authorization", format!("DeepL-Auth-Key {}", api_key))
            .form(&[
                ("text", text),
                ("source_lang", source_lang),
                ("target_lang", target_lang),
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
        "deepl"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn mock_base_url(server: &MockServer) -> String {
        format!("{}/v2/translate", server.uri())
    }

    // ==================== 正常翻译 ====================

    #[tokio::test]
    async fn test_successful_translation() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v2/translate"))
            .and(header("Authorization", "DeepL-Auth-Key test-key"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "translations": [{
                    "detected_source_language": "EN",
                    "text": "你好世界"
                }]
            })))
            .mount(&server)
            .await;

        let t =
            DeepLTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello world", "EN", "ZH", Some("test-key"))
            .await;
        assert!(result.is_ok(), "Expected Ok, got Err: {:?}", result);
        assert_eq!(result.unwrap(), "你好世界");
    }

    // ==================== 认证失败 (403) ====================

    #[tokio::test]
    async fn test_auth_failure_403() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v2/translate"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;

        let t =
            DeepLTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello", "EN", "ZH", Some("bad-key"))
            .await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 403),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== 网络超时 ====================

    #[tokio::test]
    async fn test_timeout_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v2/translate"))
            .respond_with(
                ResponseTemplate::new(200).set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;

        let t = DeepLTranslate::with_config(
            &mock_base_url(&server),
            Duration::from_millis(100),
        )
        .unwrap();

        let result = t
            .translate("hello", "EN", "ZH", Some("test-key"))
            .await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::TimeoutError => {}
            other => panic!("Expected TimeoutError, got {:?}", other),
        }
    }

    // ==================== API Key 缺失 ====================

    #[tokio::test]
    async fn test_missing_api_key() {
        let server = MockServer::start().await;
        let t =
            DeepLTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "EN", "ZH", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.to_lowercase().contains("api key"),
                    "Error should mention API key: {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== 空文本输入 ====================

    #[tokio::test]
    async fn test_empty_text_returns_error() {
        let server = MockServer::start().await;
        let t =
            DeepLTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("", "EN", "ZH", Some("test-key")).await;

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
            DeepLTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("   ", "EN", "ZH", Some("test-key")).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== name() ====================

    #[test]
    fn test_provider_name() {
        let t = DeepLTranslate::new().unwrap();
        assert_eq!(t.name(), "deepl");
    }

    #[test]
    fn test_pro_provider_name() {
        let t = DeepLTranslate::new_pro().unwrap();
        assert_eq!(t.name(), "deepl");
    }

    // ==================== parse_response 单元测试 ====================

    #[test]
    fn test_parse_response_extracts_text() {
        let body = json!({
            "translations": [{
                "detected_source_language": "EN",
                "text": "你好世界"
            }]
        });
        let result = DeepLTranslate::parse_response(&body);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好世界");
    }

    #[test]
    fn test_parse_response_malformed_returns_error() {
        let body = json!({"error": "something"});
        let result = DeepLTranslate::parse_response(&body);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_response_empty_translations_returns_error() {
        let body = json!({"translations": []});
        let result = DeepLTranslate::parse_response(&body);
        assert!(result.is_err());
    }
}
