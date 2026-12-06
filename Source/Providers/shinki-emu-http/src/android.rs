use jni::objects::{JString, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};
use reqwest::Url;

// Android routes ordinary app sockets through the per-app VPN. Its network
// can also advertise an HTTP proxy, which reqwest's environment lookup misses.
pub(super) fn http_proxy(url: &Url) -> Option<Url> {
    let outcome = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| {
            let result = select_http_proxy(env, &url.origin().ascii_serialization());
            if env.exception_check() {
                env.exception_clear();
            }
            result
        })
    });
    match outcome {
        Ok(proxy) => proxy,
        Err(_) => {
            tracing::warn!(event = "shinki.emu.android.http_proxy_lookup_failed");
            None
        }
    }
}

fn select_http_proxy(env: &mut Env<'_>, origin: &str) -> jni::errors::Result<Option<Url>> {
    let selector = env
        .call_static_method(
            jni_str!("java/net/ProxySelector"),
            jni_str!("getDefault"),
            jni_sig!("()Ljava/net/ProxySelector;"),
            &[],
        )?
        .l()?;
    if selector.as_raw().is_null() {
        return Ok(None);
    }
    let origin = env.new_string(origin)?;
    let uri = env.new_object(
        jni_str!("java/net/URI"),
        jni_sig!("(Ljava/lang/String;)V"),
        &[JValue::Object(&origin)],
    )?;
    let proxies = env
        .call_method(
            &selector,
            jni_str!("select"),
            jni_sig!("(Ljava/net/URI;)Ljava/util/List;"),
            &[JValue::Object(&uri)],
        )?
        .l()?;
    if env
        .call_method(&proxies, jni_str!("isEmpty"), jni_sig!("()Z"), &[])?
        .z()?
    {
        return Ok(None);
    }
    let proxy = env
        .call_method(
            &proxies,
            jni_str!("get"),
            jni_sig!("(I)Ljava/lang/Object;"),
            &[JValue::Int(0)],
        )?
        .l()?;
    let proxy_type = env
        .call_method(
            &proxy,
            jni_str!("type"),
            jni_sig!("()Ljava/net/Proxy$Type;"),
            &[],
        )?
        .l()?;
    let http = env
        .get_static_field(
            jni_str!("java/net/Proxy$Type"),
            jni_str!("HTTP"),
            jni_sig!("Ljava/net/Proxy$Type;"),
        )?
        .l()?;
    if !env.is_same_object(&proxy_type, &http)? {
        return Ok(None);
    }
    let address = env
        .call_method(
            &proxy,
            jni_str!("address"),
            jni_sig!("()Ljava/net/SocketAddress;"),
            &[],
        )?
        .l()?;
    let host = env
        .call_method(
            &address,
            jni_str!("getHostString"),
            jni_sig!("()Ljava/lang/String;"),
            &[],
        )?
        .l()?;
    let host = env.cast_local::<JString>(host)?.try_to_string(env)?;
    let port = env
        .call_method(&address, jni_str!("getPort"), jni_sig!("()I"), &[])?
        .i()?;
    Ok(proxy_url(&host, port))
}

fn proxy_url(host: &str, port: i32) -> Option<Url> {
    let port = u16::try_from(port).ok().filter(|port| *port != 0)?;
    let mut url = Url::parse("http://localhost").expect("constant proxy URL");
    if let Ok(address) = host.parse::<std::net::IpAddr>() {
        url.set_ip_host(address).ok()?;
    } else {
        url.set_host(Some(host)).ok()?;
    }
    url.set_port(Some(port)).ok()?;
    Some(url)
}
