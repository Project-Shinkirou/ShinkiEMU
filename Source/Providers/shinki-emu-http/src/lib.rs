//! HTTP clients that follow the application's platform network policy.

#[cfg(target_os = "android")]
mod android;

pub fn client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    let builder = builder
        .no_proxy()
        .proxy(reqwest::Proxy::custom(android::http_proxy));
    builder
}
