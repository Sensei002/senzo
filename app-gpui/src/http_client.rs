//! Reqwest-backed HTTP client for GPUI's remote image loader.
//!
//! GPUI ships a null HTTP client by default, which makes every `img("https://…")`
//! fail. This adapter keeps poster/backdrop loading on the same TLS stack
//! (rustls) already used by SENZO's core environment.

use std::sync::Arc;

use futures::{AsyncReadExt as _, FutureExt as _, future::BoxFuture};
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, http};

pub struct ReqwestHttpClient {
    client: reqwest::Client,
    user_agent: http::HeaderValue,
}

impl ReqwestHttpClient {
    pub fn new() -> Self {
        let user_agent = http::HeaderValue::from_static("SENZO-GPUI/0.1");
        let client = reqwest::Client::builder()
            .user_agent("SENZO-GPUI/0.1")
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client, user_agent }
    }
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient for ReqwestHttpClient {
    fn user_agent(&self) -> Option<&http::HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&gpui::http_client::Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = self.client.clone();
        async move {
            let (parts, mut body) = request.into_parts();
            let method = reqwest::Method::from_bytes(parts.method.as_str().as_bytes())?;
            let url = reqwest::Url::parse(&parts.uri.to_string())?;
            let mut builder = client.request(method, url);
            for (name, value) in parts.headers.iter() {
                builder = builder.header(name.as_str(), value.as_bytes());
            }

            let mut request_body = Vec::new();
            body.read_to_end(&mut request_body).await?;
            if !request_body.is_empty() {
                builder = builder.body(request_body);
            }

            let upstream = builder.send().await?;
            let status = upstream.status();
            let headers = upstream.headers().clone();
            let bytes = upstream.bytes().await?;

            let mut response = http::Response::builder().status(status.as_u16());
            for (name, value) in headers.iter() {
                response = response.header(name.as_str(), value.as_bytes());
            }
            Ok(response.body(AsyncBody::from_bytes(bytes))?)
        }
        .boxed()
    }
}

pub fn shared_client() -> Arc<dyn HttpClient> {
    Arc::new(ReqwestHttpClient::new())
}
