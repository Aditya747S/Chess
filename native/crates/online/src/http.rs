//! HTTP transport, headers, error mapping, bounded streaming downloads,
//! cancellation and small rate-limit/cache helpers.
//!
//! Network calls go through reqwest (same stack as v0.3.3 `src-tauri`). All
//! service functions take `&dyn HttpTransport` so tests can inject a fake.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use reqwest::header::{HeaderName, HeaderValue};
use std::sync::RwLock;

use crate::error::{OnlineError, Service};
use crate::secret::SecretString;

pub const APP_NAME: &str = "Chess";
pub const APP_REPO: &str = "https://github.com/Aditya747S/Chess";
pub const MAX_API_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
pub const DEFAULT_MAX_DOWNLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const DEFAULT_RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
pub const DEFAULT_DOWNLOAD_CHUNK_TIMEOUT: Duration = Duration::from_secs(60);

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

static USER_AGENT: RwLock<Option<String>> = RwLock::new(None);

/// Initializes the global User-Agent once, mirroring `initUserAgent()` in
/// `src/utils/http.ts` (version when available, repository fallback on error).
pub fn init_user_agent(version: Option<&str>) {
    let value = user_agent(version);
    if let Ok(mut guard) = USER_AGENT.write() {
        *guard = Some(value);
    }
}

pub fn current_user_agent() -> String {
    USER_AGENT
        .read()
        .ok()
        .and_then(|guard| guard.clone())
        .unwrap_or_else(|| user_agent(None))
}

/// User-Agent used by `apiHeaders` (`src/utils/http.ts`).
pub fn user_agent(version: Option<&str>) -> String {
    match version {
        Some(version) if !version.is_empty() => format!("{APP_NAME}/{version} ({APP_REPO})"),
        _ => format!("{APP_NAME} ({APP_REPO})"),
    }
}

/// Headers matching `apiHeaders(extra)` in `src/utils/http.ts`: one
/// `User-Agent` followed by extra headers. Header names keep their casing.
pub fn api_headers(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut headers = Vec::with_capacity(extra.len() + 1);
    headers.push(("User-Agent".to_owned(), current_user_agent()));
    for (name, value) in extra {
        headers.push(((*name).to_owned(), (*value).to_owned()));
    }
    headers
}

pub fn api_headers_with_version(version: Option<&str>, extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut headers = Vec::with_capacity(extra.len() + 1);
    headers.push(("User-Agent".to_owned(), user_agent(version)));
    for (name, value) in extra {
        headers.push(((*name).to_owned(), (*value).to_owned()));
    }
    headers
}

pub fn bearer_headers(token: &str) -> Vec<(String, String)> {
    vec![
        ("User-Agent".to_owned(), current_user_agent()),
        ("Authorization".to_owned(), format!("Bearer {token}")),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

impl HttpMethod {
    #[allow(dead_code)]
    fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

#[derive(Clone, Debug)]
pub struct HttpRequest {
    pub service: Service,
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Option<Duration>,
    pub max_bytes: Option<usize>,
}

impl HttpRequest {
    pub fn get(service: Service, url: impl Into<String>) -> Self {
        Self {
            service,
            method: HttpMethod::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout: None,
            max_bytes: None,
        }
    }

    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        self.headers = headers;
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    pub fn with_max_bytes(mut self, max_bytes: usize) -> Self {
        self.max_bytes = Some(max_bytes);
        self
    }
}

#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub service: Service,
    pub status: u16,
    pub status_text: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T, OnlineError> {
        serde_json::from_slice(&self.body).map_err(|error| OnlineError::Decode {
            service: self.service,
            url: self.url.clone(),
            message: error.to_string(),
        })
    }
}

pub fn http_status_error(
    service: Service,
    status: u16,
    status_text: impl Into<String>,
    url: impl Into<String>,
) -> OnlineError {
    OnlineError::HttpStatus {
        service,
        status,
        status_text: status_text.into(),
        url: url.into(),
    }
}

pub fn network_error(service: Service, url: impl Into<String>, message: impl Into<String>) -> OnlineError {
    OnlineError::Network {
        service,
        url: url.into(),
        message: message.into(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn check(&self, url: &str) -> Result<(), OnlineError> {
        if self.is_cancelled() {
            Err(OnlineError::DownloadCancelled {
                url: url.to_owned(),
            })
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug)]
pub struct DownloadRequest {
    pub service: Service,
    pub url: String,
    pub token: Option<SecretString>,
    pub headers: Vec<(String, String)>,
    pub max_bytes: Option<u64>,
    pub total_size_hint: Option<u64>,
    pub timeout: Option<Duration>,
    pub chunk_timeout: Option<Duration>,
    pub cancel: CancelToken,
}

impl DownloadRequest {
    pub fn new(service: Service, url: impl Into<String>) -> Self {
        Self {
            service,
            url: url.into(),
            token: None,
            headers: Vec::new(),
            max_bytes: None,
            total_size_hint: None,
            timeout: None,
            chunk_timeout: None,
            cancel: CancelToken::new(),
        }
    }

    pub fn with_token(mut self, token: Option<&SecretString>) -> Self {
        self.token = token.cloned();
        self
    }

    pub fn with_max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = Some(max_bytes);
        self
    }

    pub fn with_total_size_hint(mut self, total_size: Option<u64>) -> Self {
        self.total_size_hint = total_size;
        self
    }

    pub fn with_cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = cancel;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadSummary {
    pub bytes: u64,
    pub total_size: Option<u64>,
}

/// Streaming sink: receives chunks in order. Returning an error aborts the
/// download; partial files are the caller's responsibility (matching v0.3.3
/// `download_file`, which writes the file only after the full body arrives
/// or streams into a caller-owned writer).
pub type ChunkSink<'a> = &'a mut (dyn FnMut(&[u8]) -> Result<(), OnlineError> + Send);

pub trait HttpTransport: Send + Sync {
    fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>>;

    fn download<'a>(
        &'a self,
        request: DownloadRequest,
        sink: ChunkSink<'a>,
    ) -> BoxFuture<'a, Result<DownloadSummary, OnlineError>>;
}

/// reqwest-backed production transport using the same HTTP stack/versions as
/// v0.3.3 (`reqwest 0.13.5` in `src-tauri/Cargo.toml`).
#[derive(Clone, Debug, Default)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }

    pub fn with_client(client: reqwest::Client) -> Self {
        Self { client }
    }

    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

fn encode_header_pairs(headers: &[(String, String)]) -> Result<Vec<(HeaderName, HeaderValue)>, OnlineError> {
    let mut out = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|error| {
            OnlineError::InvalidResponse {
                detail: format!("invalid header name {}: {error}", name),
            }
        })?;
        let header_value = HeaderValue::from_str(value).map_err(|error| {
            OnlineError::InvalidResponse {
                detail: format!("invalid header value for {name}: {error}"),
            }
        })?;
        out.push((header_name, header_value));
    }
    Ok(out)
}

impl HttpTransport for ReqwestTransport {
    fn send<'a>(&'a self, request: HttpRequest) -> BoxFuture<'a, Result<HttpResponse, OnlineError>> {
        Box::pin(async move {
            let encoded = encode_header_pairs(&request.headers)?;
            let method = match request.method {
                HttpMethod::Get => reqwest::Method::GET,
                HttpMethod::Post => reqwest::Method::POST,
            };
            let mut builder = self.client.request(method, &request.url);
            for (name, value) in encoded {
                builder = builder.header(name, value);
            }
            if let Some(body) = request.body {
                builder = builder.body(body);
            }
            let timeout = request.timeout.unwrap_or(DEFAULT_RESPONSE_TIMEOUT);
            builder = builder.timeout(timeout);
            let response = builder.send().await.map_err(|error| {
                network_error(request.service, request.url.clone(), error.to_string())
            })?;
            let status = response.status();
            let status_text = status.canonical_reason().unwrap_or("").to_owned();
            let url = response.url().to_string();
            if !status.is_success() {
                return Err(OnlineError::HttpStatus {
                    service: request.service,
                    status: status.as_u16(),
                    status_text,
                    url,
                });
            }
            let collected_headers: Vec<(String, String)> = response
                .headers()
                .iter()
                .filter_map(|(name, value)| {
                    value
                        .to_str()
                        .ok()
                        .map(|value| (name.as_str().to_owned(), value.to_owned()))
                })
                .collect();
            let limit = request.max_bytes.unwrap_or(MAX_API_RESPONSE_BYTES);
            let mut body = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(next) = stream.next().await {
                let chunk = next.map_err(|error| {
                    network_error(request.service, url.clone(), error.to_string())
                })?;
                if body.len().saturating_add(chunk.len()) > limit {
                    return Err(OnlineError::DownloadTooLarge {
                        url,
                        limit: limit as u64,
                    });
                }
                body.extend_from_slice(&chunk);
            }
            Ok(HttpResponse {
                service: request.service,
                status: status.as_u16(),
                status_text,
                url,
                headers: collected_headers,
                body,
            })
        })
    }

    fn download<'a>(
        &'a self,
        request: DownloadRequest,
        sink: ChunkSink<'a>,
    ) -> BoxFuture<'a, Result<DownloadSummary, OnlineError>> {
        Box::pin(async move {
            // Dataset URLs from the catalog can contain raw spaces; percent-encode
            // them so every HTTP client parses the URL the same way (fs.rs).
            let url = request.url.replace(' ', "%20");
            let encoded = encode_header_pairs(&request.headers)?;
            let mut builder = self.client.get(&url);
            if let Some(token) = &request.token {
                let value = HeaderValue::from_str(&format!("Bearer {}", token.expose_secret()))
                    .map_err(|error| OnlineError::InvalidResponse {
                        detail: format!("invalid Authorization header: {error}"),
                    })?;
                builder = builder.header(reqwest::header::AUTHORIZATION, value);
            }
            for (name, value) in encoded {
                builder = builder.header(name, value);
            }
            if let Some(timeout) = request.timeout {
                builder = builder.timeout(timeout);
            }
            let response = builder.send().await.map_err(|error| {
                network_error(request.service, url.clone(), error.to_string())
            })?;
            let status = response.status();
            if !status.is_success() {
                let status_text = status.canonical_reason().unwrap_or("").to_owned();
                return Err(OnlineError::HttpStatus {
                    service: request.service,
                    status: status.as_u16(),
                    status_text,
                    url: response.url().to_string(),
                });
            }
            let total_size = request
                .total_size_hint
                .or_else(|| response.content_length());
            let limit = request.max_bytes.unwrap_or(DEFAULT_MAX_DOWNLOAD_BYTES);
            let chunk_timeout = request.chunk_timeout.unwrap_or(DEFAULT_DOWNLOAD_CHUNK_TIMEOUT);
            let mut stream = response.bytes_stream();
            let mut bytes = 0u64;
            loop {
                request.cancel.check(&url)?;
                let next = tokio::time::timeout(chunk_timeout, stream.next())
                    .await
                    .map_err(|_| {
                        network_error(request.service, url.clone(), "download timed out")
                    })?;
                let Some(next) = next else {
                    break;
                };
                let chunk = next.map_err(|error| {
                    network_error(request.service, url.clone(), error.to_string())
                })?;
                bytes = bytes.saturating_add(chunk.len() as u64);
                if bytes > limit {
                    return Err(OnlineError::DownloadTooLarge {
                        url: url.clone(),
                        limit,
                    });
                }
                sink(&chunk)?;
            }
            request.cancel.check(&url)?;
            Ok(DownloadSummary {
                bytes,
                total_size,
            })
        })
    }
}

/// Token-bucket approximation of the governor `Quota::per_second` used by
/// v0.3.3 `src-tauri/src/chess.rs` (engine event stream limited to 5/s).
#[derive(Clone, Debug)]
pub struct RateLimiter {
    capacity: f64,
    tokens: f64,
    refill_per_second: f64,
    last: Instant,
}

impl RateLimiter {
    pub fn per_second(rate: u32) -> Self {
        let capacity = f64::from(rate.max(1));
        Self {
            capacity,
            tokens: capacity,
            refill_per_second: capacity,
            last: Instant::now(),
        }
    }

    pub fn check(&mut self) -> bool {
        self.check_at(Instant::now())
    }

    pub fn check_at(&mut self, now: Instant) -> bool {
        if now > self.last {
            let elapsed = now.duration_since(self.last).as_secs_f64();
            self.tokens = (self.tokens + elapsed * self.refill_per_second).min(self.capacity);
            self.last = now;
        }
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Fixed-capacity FIFO cache. The v0.3.3 cloud-eval/chessdb caches were
/// unbounded `Map`s; the native contract requires bounded caches.
#[derive(Clone, Debug)]
pub struct BoundedCache<K, V> {
    capacity: usize,
    map: HashMap<K, V>,
    order: VecDeque<K>,
}

impl<K: Eq + std::hash::Hash + Clone, V> BoundedCache<K, V> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.map.get(key)
    }

    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(previous) = self.map.insert(key.clone(), value) {
            return Some(previous);
        }
        self.order.push_back(key);
        while self.map.len() > self.capacity {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            } else {
                break;
            }
        }
        None
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let value = self.map.remove(key);
        if value.is_some() {
            if let Some(index) = self.order.iter().position(|item| item == key) {
                self.order.remove(index);
            }
        }
        value
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::parse_query_pairs;

    #[test]
    fn user_agent_and_headers_match_current() {
        assert_eq!(
            user_agent(Some("0.3.3")),
            "Chess/0.3.3 (https://github.com/Aditya747S/Chess)"
        );
        assert_eq!(user_agent(None), "Chess (https://github.com/Aditya747S/Chess)");
        let headers = api_headers(&[("Accept", "application/json")]);
        assert_eq!(headers[0].0, "User-Agent");
        assert_eq!(headers[0].1, "Chess (https://github.com/Aditya747S/Chess)");
        assert_eq!(headers[1], ("Accept".to_owned(), "application/json".to_owned()));
    }

    #[test]
    fn rate_limiter_allows_five_per_second_then_refills() {
        let mut limiter = RateLimiter::per_second(5);
        let start = Instant::now();
        for _ in 0..5 {
            assert!(limiter.check_at(start));
        }
        assert!(!limiter.check_at(start));
        assert!(limiter.check_at(start + Duration::from_millis(200)));
    }

    #[test]
    fn bounded_cache_evicts_oldest() {
        let mut cache = BoundedCache::new(2);
        cache.insert("a", 1);
        cache.insert("b", 2);
        cache.insert("c", 3);
        assert_eq!(cache.len(), 2);
        assert!(cache.get(&"a").is_none());
        assert_eq!(cache.get(&"b"), Some(&2));
        assert_eq!(cache.get(&"c"), Some(&3));
    }

    #[test]
    fn callback_query_parse_helper_is_available() {
        assert_eq!(parse_query_pairs("a=1&b=2").len(), 2);
    }

    #[test]
    fn cancel_token_marks_requests_cancelled() {
        let cancel = CancelToken::new();
        assert!(cancel.check("https://example.com").is_ok());
        cancel.cancel();
        assert!(cancel.is_cancelled());
        let error = cancel.check("https://example.com").unwrap_err();
        assert!(matches!(error, OnlineError::DownloadCancelled { .. }));
    }
}
