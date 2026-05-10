use crate::translator::{TranslateError, TranslationProvider};
use async_trait::async_trait;
use std::fmt::Write;
use std::time::Duration;

const DEFAULT_BASE_URL: &str = "https://fanyi-api.baidu.com/api/trans/vip/translate";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);

/// 百度翻译适配器
///
/// 使用百度翻译开放平台 API 实现翻译功能。
/// API 密钥格式为 `appid:secret`，通过 `api_key` 参数传入。
pub struct BaiduTranslate {
    client: reqwest::Client,
    base_url: String,
}

impl BaiduTranslate {
    /// 创建使用默认配置的百度翻译适配器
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

    /// 解析 api_key，期望格式为 `"appid:secret"`
    ///
    /// 返回 `(appid, secret)` 元组，格式不符时返回 `InvalidInput` 错误。
    fn parse_api_key(api_key: Option<&str>) -> Result<(&str, &str), TranslateError> {
        let key = api_key.ok_or_else(|| {
            TranslateError::InvalidInput(
                "Baidu Translate requires api_key in format 'appid:secret'".to_string(),
            )
        })?;

        let (appid, secret) = key.split_once(':').ok_or_else(|| {
            TranslateError::InvalidInput("api_key must be in format 'appid:secret'".to_string())
        })?;

        if appid.is_empty() {
            return Err(TranslateError::InvalidInput(
                "appid must not be empty".to_string(),
            ));
        }

        if secret.is_empty() {
            return Err(TranslateError::InvalidInput(
                "secret must not be empty".to_string(),
            ));
        }

        Ok((appid, secret))
    }

    /// 计算百度签名：`MD5(appid + query + salt + secret)`
    fn compute_sign(appid: &str, query: &str, salt: &str, secret: &str) -> String {
        let input = format!("{}{}{}{}", appid, query, salt, secret);
        md5_hex(input.as_bytes())
    }

    /// 生成请求 salt（基于当前时间戳）
    fn generate_salt() -> String {
        use std::time::SystemTime;
        let duration = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap();
        format!("{}{}", duration.as_secs(), duration.subsec_nanos())
    }

    /// 解析百度翻译 API 的 JSON 响应，提取翻译文本
    fn parse_response(body: &serde_json::Value) -> Result<String, TranslateError> {
        if let Some(error_code) = body.get("error_code").and_then(|v| v.as_str()) {
            let error_msg = body
                .get("error_msg")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown error");
            let code = error_code.parse::<u16>().unwrap_or(0);
            return Err(TranslateError::ApiError {
                code,
                message: error_msg.to_string(),
            });
        }

        let results = body
            .get("trans_result")
            .and_then(|v| v.as_array())
            .ok_or_else(|| TranslateError::ApiError {
                code: 200,
                message: "Missing trans_result in response".to_string(),
            })?;

        let mut translated = String::new();
        for item in results {
            if let Some(dst) = item.get("dst").and_then(|v| v.as_str()) {
                if !translated.is_empty() {
                    translated.push('\n');
                }
                translated.push_str(dst);
            }
        }

        if translated.is_empty() {
            return Err(TranslateError::ApiError {
                code: 200,
                message: "No translation result".to_string(),
            });
        }

        Ok(translated)
    }
}

#[async_trait]
impl TranslationProvider for BaiduTranslate {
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

        let (appid, secret) = Self::parse_api_key(api_key)?;

        let salt = Self::generate_salt();
        let sign = Self::compute_sign(appid, text, &salt, secret);

        let response = self
            .client
            .get(&self.base_url)
            .query(&[
                ("q", text),
                ("from", source_lang),
                ("to", target_lang),
                ("appid", appid),
                ("salt", salt.as_str()),
                ("sign", sign.as_str()),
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
        "baidu"
    }
}

/// 计算 MD5 哈希并返回小写十六进制字符串
fn md5_hex(input: &[u8]) -> String {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20,
        5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let mut state: [u32; 4] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476];

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }

        let (mut a, mut b, mut c, mut d) = (state[0], state[1], state[2], state[3]);

        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i as usize),
                16..=31 => ((d & b) | (c & !d), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };

            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }

    let mut result = String::with_capacity(32);
    for s in &state {
        for b in s.to_le_bytes() {
            write!(result, "{:02x}", b).unwrap();
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn mock_base_url(server: &MockServer) -> String {
        format!("{}/api/trans/vip/translate", server.uri())
    }

    // ==================== 正常翻译 ====================

    #[tokio::test]
    async fn test_successful_translation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/trans/vip/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "from": "en",
                "to": "zh",
                "trans_result": [{"src": "hello", "dst": "你好"}]
            })))
            .mount(&server)
            .await;

        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("testappid:testsecret"))
            .await;

        assert!(result.is_ok(), "Expected Ok, got Err: {:?}", result);
        assert_eq!(result.unwrap(), "你好");
    }

    #[tokio::test]
    async fn test_multi_result_translation() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/trans/vip/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "from": "en",
                "to": "zh",
                "trans_result": [
                    {"src": "hello", "dst": "你好"},
                    {"src": "world", "dst": "世界"}
                ]
            })))
            .mount(&server)
            .await;

        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello world", "en", "zh", Some("testappid:testsecret"))
            .await;

        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好\n世界");
    }

    // ==================== 签名验证 ====================

    #[tokio::test]
    async fn test_sign_parameter_present() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/trans/vip/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "from": "en",
                "to": "zh",
                "trans_result": [{"src": "hello", "dst": "你好"}]
            })))
            .mount(&server)
            .await;

        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("testappid:testsecret"))
            .await;
        assert!(result.is_ok());

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);

        let params: std::collections::HashMap<_, _> = requests[0].url.query_pairs().collect();
        assert!(params.contains_key("sign"), "sign parameter must be present");
        assert_eq!(params.get("appid").unwrap(), "testappid");
        assert_eq!(params.get("q").unwrap(), "hello");
        assert_eq!(params.get("from").unwrap(), "en");
        assert_eq!(params.get("to").unwrap(), "zh");
        assert!(params.contains_key("salt"), "salt parameter must be present");
    }

    // ==================== API 错误 ====================

    #[tokio::test]
    async fn test_api_error_invalid_sign() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/trans/vip/translate"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "error_code": "54001",
                "error_msg": "Invalid Sign"
            })))
            .mount(&server)
            .await;

        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("testappid:testsecret"))
            .await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, message } => {
                assert_eq!(code, 54001);
                assert_eq!(message, "Invalid Sign");
            }
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_api_error_http_500() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/trans/vip/translate"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("hello", "en", "zh", Some("testappid:testsecret"))
            .await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, .. } => assert_eq!(code, 500),
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    // ==================== api_key 缺失/格式错误 ====================

    #[tokio::test]
    async fn test_missing_api_key() {
        let server = MockServer::start().await;
        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", None).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.contains("appid:secret"),
                    "Error should mention format: {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
        // No request should have been sent
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_malformed_api_key_no_colon() {
        let server = MockServer::start().await;
        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", Some("justakey")).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(
                    msg.contains("appid:secret"),
                    "Error should mention format: {}",
                    msg
                );
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_empty_appid() {
        let server = MockServer::start().await;
        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t.translate("hello", "en", "zh", Some(":secret")).await;

        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::InvalidInput(msg) => {
                assert!(msg.contains("appid"), "Error: {}", msg);
            }
            other => panic!("Expected InvalidInput, got {:?}", other),
        }
    }

    // ==================== 空文本 ====================

    #[tokio::test]
    async fn test_empty_text_returns_error() {
        let server = MockServer::start().await;
        let t = BaiduTranslate::with_config(&mock_base_url(&server), DEFAULT_TIMEOUT).unwrap();
        let result = t
            .translate("", "en", "zh", Some("testappid:testsecret"))
            .await;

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

    // ==================== name() ====================

    #[test]
    fn test_provider_name() {
        let t = BaiduTranslate::new().unwrap();
        assert_eq!(t.name(), "baidu");
    }

    // ==================== MD5 单元测试 ====================

    #[test]
    fn test_md5_empty() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    }

    #[test]
    fn test_md5_hello() {
        assert_eq!(md5_hex(b"hello"), "5d41402abc4b2a76b9719d911017c592");
    }

    #[test]
    fn test_md5_fox() {
        assert_eq!(
            md5_hex(b"The quick brown fox jumps over the lazy dog"),
            "9e107d9d372bb6826bd81d3542a419d6"
        );
    }

    // ==================== 签名计算单元测试 ====================

    #[test]
    fn test_compute_sign_known_inputs() {
        let sign = BaiduTranslate::compute_sign("appid", "hello", "1234", "key123");
        let expected_input = "appidhello1234key123";
        assert_eq!(sign, md5_hex(expected_input.as_bytes()));
    }

    // ==================== parse_response 单元测试 ====================

    #[test]
    fn test_parse_response_extracts_translation() {
        let body = json!({
            "from": "en",
            "to": "zh",
            "trans_result": [{"src": "hello", "dst": "你好"}]
        });
        let result = BaiduTranslate::parse_response(&body);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "你好");
    }

    #[test]
    fn test_parse_response_api_error() {
        let body = json!({
            "error_code": "54001",
            "error_msg": "Invalid Sign"
        });
        let result = BaiduTranslate::parse_response(&body);
        assert!(result.is_err());
        match result.unwrap_err() {
            TranslateError::ApiError { code, message } => {
                assert_eq!(code, 54001);
                assert_eq!(message, "Invalid Sign");
            }
            other => panic!("Expected ApiError, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_response_missing_trans_result() {
        let body = json!({"from": "en", "to": "zh"});
        let result = BaiduTranslate::parse_response(&body);
        assert!(result.is_err());
    }
}
