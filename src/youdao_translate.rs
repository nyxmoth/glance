use crate::translator::{TranslateError, TranslationProvider};
use async_trait::async_trait;
use std::fmt::Write;

const YOUDAO_API_URL: &str = "https://openapi.youdao.com/api";

// ---------------------------------------------------------------------------
// 纯 Rust SHA-256 实现（避免引入 sha2 额外依赖）
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
    0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
    0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const SHA256_H_INIT: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
    0x1f83d9ab, 0x5be0cd19,
];

/// Compute SHA-256 digest and return lowercase hex string.
fn sha256_hex(data: &[u8]) -> String {
    let mut h = SHA256_H_INIT;

    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::from(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for val in h {
        write!(out, "{:08x}", val).unwrap();
    }
    out
}

// ---------------------------------------------------------------------------
// YoudaoTranslate
// ---------------------------------------------------------------------------

/// 有道翻译 API 适配器。
///
/// 实现了 [`TranslationProvider`] trait，通过有道开放平台进行翻译。
/// 使用前需在 `api_key` 中传入 `appKey:secret` 格式的密钥。
pub struct YoudaoTranslate {
    client: reqwest::Client,
    base_url: String,
}

impl YoudaoTranslate {
    /// 创建使用默认配置的有道翻译适配器。
    ///
    /// 默认连接 `https://openapi.youdao.com/api`，超时 10 秒。
    /// reqwest 客户端自动读取 `HTTP_PROXY` / `HTTPS_PROXY` 环境变量。
    pub fn new() -> Result<Self, TranslateError> {
        Self::build(YOUDAO_API_URL)
    }

    /// 使用自定义 base_url 构建（供测试使用）。
    #[cfg(test)]
    fn with_base_url(base_url: &str) -> Result<Self, TranslateError> {
        Self::build(base_url)
    }

    fn build(base_url: &str) -> Result<Self, TranslateError> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| TranslateError::NetworkError(e.to_string()))?;
        Ok(Self {
            client,
            base_url: base_url.to_string(),
        })
    }

    /// 计算有道 API 签名：`SHA256(appKey + query + salt + secret)`。
    pub fn compute_sign(app_key: &str, query: &str, salt: &str, secret: &str) -> String {
        let input = format!("{}{}{}{}", app_key, query, salt, secret);
        sha256_hex(input.as_bytes())
    }

    /// 解析有道翻译 API 的 JSON 响应，提取翻译文本。
    pub fn parse_response(body: &serde_json::Value) -> Result<String, TranslateError> {
        let error_code = body
            .get("errorCode")
            .and_then(|v| v.as_str())
            .unwrap_or("0");

        if error_code != "0" {
            let code: u16 = error_code.parse().unwrap_or(999);
            return Err(TranslateError::ApiError {
                code,
                message: format!("Youdao API error code {}", error_code),
            });
        }

        body.get("translation")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .ok_or_else(|| TranslateError::ApiError {
                code: 0,
                message: "Missing translation field in response".to_string(),
            })
    }
}

#[async_trait]
impl TranslationProvider for YoudaoTranslate {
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

        let api_key = api_key.ok_or_else(|| {
            TranslateError::InvalidInput(
                "Youdao requires api_key in format 'appKey:secret'".to_string(),
            )
        })?;

        let (app_key, secret) = api_key.split_once(':').ok_or_else(|| {
            TranslateError::InvalidInput(
                "api_key must be in format 'appKey:secret'".to_string(),
            )
        })?;

        if app_key.is_empty() || secret.is_empty() {
            return Err(TranslateError::InvalidInput(
                "appKey and secret must not be empty".to_string(),
            ));
        }

        let salt = format!(
            "{}",
            std::time::SystemTime::now()
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        );
        let sign = Self::compute_sign(app_key, text, &salt, secret);

        let response = self
            .client
            .get(&self.base_url)
            .query(&[
                ("q", text.to_string()),
                ("from", source_lang.to_string()),
                ("to", target_lang.to_string()),
                ("appKey", app_key.to_string()),
                ("salt", salt),
                ("sign", sign),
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
        "youdao"
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn mock_base_url(server: &MockServer) -> String {
        format!("{}/api", server.uri())
    }

    // ==================== SHA-256 单元测试 ====================

    #[test]
    fn test_sha256_empty() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_sha256_abc() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn test_compute_sign_deterministic() {
        let a = YoudaoTranslate::compute_sign("appKey", "hello", "salt123", "secret");
        let b = YoudaoTranslate::compute_sign("appKey", "hello", "salt123", "secret");
        assert_eq!(a, b);
        assert_eq!(a, sha256_hex(b"appKeyhellosalt123secret"));
    }

    // ==================== parse_response 单元测试 ====================

    #[test]
    fn test_parse_response_success() {
        let body = json!({ "errorCode": "0", "translation": ["你好世界"] });
        assert_eq!(
            YoudaoTranslate::parse_response(&body).unwrap(),
            "你好世界"
        );
    }

    #[test]
    fn test_parse_response_error_202() {
        let body = json!({ "errorCode": "202" });
        let err = YoudaoTranslate::parse_response(&body).unwrap_err();
        match err {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 202),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_response_missing_translation_field() {
        let body = json!({ "errorCode": "0" });
        assert!(YoudaoTranslate::parse_response(&body).is_err());
    }

    // ==================== 正常翻译 ====================

    #[tokio::test]
    async fn test_successful_translation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errorCode": "0",
                "translation": ["你好"]
            })))
            .mount(&server)
            .await;

        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("testkey:testsecret"))
            .await;
        assert!(result.is_ok(), "Expected Ok, got {:?}", result);
        assert_eq!(result.unwrap(), "你好");
    }

    // ==================== 签名参数存在性 ====================

    #[tokio::test]
    async fn test_request_contains_sign_and_salt_and_appkey() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errorCode": "0",
                "translation": ["test"]
            })))
            .mount(&server)
            .await;

        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("myappk:mysec"))
            .await;
        assert!(result.is_ok());

        let requests = server.received_requests().await;
        let requests = requests.expect("should have received requests");
        assert_eq!(requests.len(), 1, "Should have received exactly one request");

        let query = requests[0].url.query().unwrap_or("");
        assert!(query.contains("sign="), "query should contain sign param");
        assert!(query.contains("salt="), "query should contain salt param");
        assert!(
            query.contains("appKey=myappk"),
            "query should contain appKey param"
        );
        assert!(query.contains("q=hello"), "query should contain q param");
        assert!(
            query.contains("from=en"),
            "query should contain from param"
        );
        assert!(query.contains("to=zh"), "query should contain to param");
    }

    // ==================== API 错误码 ====================

    #[tokio::test]
    async fn test_api_error_code_202() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errorCode": "202"
            })))
            .mount(&server)
            .await;

        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("key:secret"))
            .await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 202),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_api_error_code_203() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "errorCode": "203"
            })))
            .mount(&server)
            .await;

        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("key:secret"))
            .await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 203),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_http_500() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("key:secret"))
            .await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 500),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== appKey 缺失 / 格式错误 ====================

    #[tokio::test]
    async fn test_missing_api_key() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(msg.contains("appKey"), "should mention appKey: {}", msg);
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_malformed_api_key_no_colon() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("no_colon_here"))
            .await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.contains("appKey:secret"),
                    "should mention format: {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_empty_app_key_part() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t.translate("hello", "en", "zh", Some(":secret")).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_empty_secret_part() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t.translate("hello", "en", "zh", Some("appkey:")).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== 空文本 ====================

    #[tokio::test]
    async fn test_empty_text_returns_error() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t.translate("", "en", "zh", Some("key:secret")).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.to_lowercase().contains("empty"),
                    "should mention empty: {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_whitespace_only_text_returns_error() {
        let server = MockServer::start().await;
        let t = YoudaoTranslate::with_base_url(&mock_base_url(&server)).unwrap();
        let result = t.translate("   ", "en", "zh", Some("key:secret")).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(_) => {}
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== name() ====================

    #[test]
    fn test_provider_name() {
        let t = YoudaoTranslate::new().unwrap();
        assert_eq!(t.name(), "youdao");
    }
}
