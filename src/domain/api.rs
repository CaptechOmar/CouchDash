//! Shared request helpers and tolerant JSON accessors used by every service module.
use crate::core::{
    config::ServiceConfig,
    http::{HttpError, KeyAuth, Method, Response, Transport},
};
use serde_json::Value;

pub type ApiResult<T> = Result<T, String>;

/// Turns an unexpected response into a hint about which setting is wrong.
pub fn explain(response: &Response, name: &str) -> String {
    match response.status {
        301 | 302 | 307 | 308 => match &response.location {
            Some(to) if to.starts_with("https://") => {
                "The server redirects to HTTPS: switch HTTPS on".into()
            }
            Some(to) if to.contains("login") || to.contains("auth") => {
                "Redirected to a login page: set the proxy username and password".into()
            }
            _ => "The server redirected: check the base URL".into(),
        },
        401 | 403 if response.basic_challenge => {
            "The proxy wants a login: set username and password".into()
        }
        401 | 403 => "API key rejected".into(),
        404 => format!("{name} not found here: check the base URL"),
        502..=504 => "The reverse proxy could not reach the app".into(),
        200..=299 if response.looks_like_html() => {
            "Got a web page instead of the API: check the base URL".into()
        }
        code => {
            // *arr and Seerr validation errors carry a readable message.
            let detail = response
                .json()
                .and_then(|json| {
                    json.get("message")
                        .or_else(|| json.get(0).and_then(|e| e.get("errorMessage")))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            if detail.is_empty() {
                format!("Unexpected answer from the server (HTTP {code})")
            } else {
                format!("{name}: {detail}")
            }
        }
    }
}

pub fn net(error: HttpError) -> String {
    error.to_string()
}

pub fn send_json(
    t: &dyn Transport,
    config: &ServiceConfig,
    method: Method,
    path: &str,
    auth: KeyAuth,
    body: Option<&Value>,
    name: &str,
) -> ApiResult<Value> {
    if !config.configured() {
        return Err(format!("{name} is not set up"));
    }
    let response = t.send(method, config, path, auth, body).map_err(net)?;
    if response.status / 100 != 2 || response.looks_like_html() {
        return Err(explain(&response, name));
    }
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    response
        .json()
        .ok_or_else(|| format!("{name} sent something that is not JSON"))
}

pub fn get_json(
    t: &dyn Transport,
    config: &ServiceConfig,
    path: &str,
    auth: KeyAuth,
    name: &str,
) -> ApiResult<Value> {
    send_json(t, config, Method::Get, path, auth, None, name)
}

pub fn get_bytes(
    t: &dyn Transport,
    config: &ServiceConfig,
    path: &str,
    auth: KeyAuth,
) -> ApiResult<Vec<u8>> {
    let response = t.get(config, path, auth).map_err(net)?;
    if response.status / 100 != 2 {
        return Err(format!("HTTP {}", response.status));
    }
    Ok(response.body)
}

pub fn query_escape(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn s(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn i(v: &Value, key: &str) -> i64 {
    match v.get(key) {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f as i64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        _ => 0,
    }
}

pub fn f(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.),
        _ => 0.,
    }
}

pub fn b(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s == "True" || s == "true" || s == "1",
        Some(Value::Number(n)) => n.as_i64() == Some(1),
        _ => false,
    }
}

pub fn arr<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

#[cfg(test)]
pub mod fake {
    //! An in-memory transport for tests: canned responses by method and path prefix.
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub struct Fake {
        routes: Vec<(Method, String, u16, String)>,
        /// Response headers by route index (same order as `routes`).
        route_headers: Vec<Vec<(String, String)>>,
        pub calls: Mutex<Vec<(Method, String, Option<Value>)>>,
        /// The headers of each `send_with` call, in order.
        pub sent_headers: Mutex<Vec<Vec<(String, String)>>>,
    }

    impl Fake {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn on(mut self, method: Method, path: &str, status: u16, body: &str) -> Self {
            self.routes
                .push((method, path.to_owned(), status, body.to_owned()));
            self.route_headers.push(Vec::new());
            self
        }

        /// Like `on`, with response headers (for example `set-cookie`).
        pub fn on_headers(
            mut self,
            method: Method,
            path: &str,
            status: u16,
            body: &str,
            headers: &[(&str, &str)],
        ) -> Self {
            self = self.on(method, path, status, body);
            *self.route_headers.last_mut().unwrap() = headers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            self
        }

        fn answer(&self, method: Method, path: &str) -> Result<Response, HttpError> {
            let route = self
                .routes
                .iter()
                .enumerate()
                .filter(|(_, (m, p, _, _))| *m == method && path.starts_with(p.as_str()))
                .max_by_key(|(_, (_, p, _, _))| p.len());
            match route {
                Some((n, (_, _, status, body))) => Ok(Response {
                    status: *status,
                    location: None,
                    content_type: "application/json".into(),
                    basic_challenge: false,
                    headers: self.route_headers[n].clone(),
                    body: body.as_bytes().to_vec(),
                }),
                None => Err(HttpError::ConnectionFailed),
            }
        }

        pub fn called(&self, method: Method, prefix: &str) -> Option<Option<Value>> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .find(|(m, p, _)| *m == method && p.starts_with(prefix))
                .map(|(_, _, body)| body.clone())
        }
    }

    impl Transport for Fake {
        fn send(
            &self,
            method: Method,
            _config: &ServiceConfig,
            path: &str,
            _auth: KeyAuth,
            body: Option<&Value>,
        ) -> Result<Response, HttpError> {
            self.calls
                .lock()
                .unwrap()
                .push((method, path.to_owned(), body.cloned()));
            self.answer(method, path)
        }

        fn send_with(
            &self,
            method: Method,
            _config: &ServiceConfig,
            path: &str,
            headers: &[(String, String)],
            body: crate::core::http::Body<'_>,
        ) -> Result<Response, HttpError> {
            use crate::core::http::Body;
            let recorded = match body {
                Body::None => None,
                Body::Json(v) => Some(v.clone()),
                Body::Form(f) => Some(Value::Object(
                    f.iter()
                        .map(|(k, v)| ((*k).to_owned(), (*v).into()))
                        .collect(),
                )),
            };
            self.calls
                .lock()
                .unwrap()
                .push((method, path.to_owned(), recorded));
            self.sent_headers.lock().unwrap().push(headers.to_vec());
            self.answer(method, path)
        }

        fn fetch_public(&self, _url: &str) -> Result<Vec<u8>, HttpError> {
            Err(HttpError::ConnectionFailed)
        }
    }

    pub fn config() -> ServiceConfig {
        ServiceConfig {
            enabled: true,
            host: "192.168.1.20".into(),
            api_key: "0123456789abcdef".into(),
            ..Default::default()
        }
    }
}
