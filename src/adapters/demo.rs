//! Browser demo transport: every request is answered by the invented data in
//! `tools/mock-data.mjs`, which the demo page loads before the app starts (`web/`). Nothing
//! leaves the browser.
use crate::core::{
    config::ServiceConfig,
    http::{Body, HttpError, KeyAuth, Method, Response, Transport},
};
use serde_json::{Map, Value, json};

unsafe extern "C" {
    /// Implemented in `web/brewdash-lib.js`. Takes a JSON request; returns a `malloc`ed buffer:
    /// status (u32 LE), content-type length (u32 LE), content type, body.
    fn brewdash_mock(request: *const u8, len: usize, out_len: *mut usize) -> *mut u8;
    fn free(ptr: *mut u8);
}

#[derive(Default)]
pub struct DemoTransport;

fn call(request: &Value) -> Result<Response, HttpError> {
    let text = request.to_string();
    let mut len = 0usize;
    // SAFETY: the JS side reads `text` and returns a buffer of `len` bytes allocated with
    // malloc, which is freed here after copying.
    let bytes = unsafe {
        let ptr = brewdash_mock(text.as_ptr(), text.len(), &mut len);
        if ptr.is_null() {
            return Err(HttpError::ConnectionFailed);
        }
        let copy = std::slice::from_raw_parts(ptr, len).to_vec();
        free(ptr);
        copy
    };
    let u32_at = |o: usize| {
        bytes
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let (Some(status), Some(type_len)) = (u32_at(0), u32_at(4)) else {
        return Err(HttpError::Other("Bad demo response".into()));
    };
    let content_type = String::from_utf8_lossy(bytes.get(8..8 + type_len).unwrap_or_default());
    Ok(Response {
        status: status as u16,
        location: None,
        content_type: content_type.into_owned(),
        basic_challenge: false,
        headers: Vec::new(),
        body: bytes.get(8 + type_len..).unwrap_or_default().to_vec(),
    })
}

impl Transport for DemoTransport {
    fn send(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        auth: KeyAuth,
        body: Option<&Value>,
    ) -> Result<Response, HttpError> {
        let url = config
            .url(path_and_query)
            .ok_or(HttpError::InvalidAddress)?;
        let mut headers = Map::new();
        if !config.api_key.is_empty() {
            let key = config.api_key.clone();
            match auth {
                KeyAuth::Header => drop(headers.insert("x-api-key".into(), key.into())),
                KeyAuth::Bearer => {
                    headers.insert("authorization".into(), format!("Bearer {key}").into());
                }
                KeyAuth::Trakt => {
                    headers.insert("trakt-api-key".into(), key.into());
                    headers.insert("trakt-api-version".into(), "2".into());
                }
                KeyAuth::None => {}
            }
        }
        let method = match method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        };
        call(&json!({ "method": method, "url": url, "headers": headers, "body": body }))
    }

    fn send_with(
        &self,
        method: Method,
        config: &ServiceConfig,
        path_and_query: &str,
        headers: &[(String, String)],
        body: Body<'_>,
    ) -> Result<Response, HttpError> {
        let url = config
            .url(path_and_query)
            .ok_or(HttpError::InvalidAddress)?;
        let mut map = Map::new();
        for (k, v) in headers {
            map.insert(k.to_ascii_lowercase(), v.clone().into());
        }
        let method = match method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        };
        let body = match body {
            Body::None => Value::Null,
            Body::Json(v) => v.clone(),
            Body::Form(fields) => Value::Object(
                fields
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).into()))
                    .collect(),
            ),
        };
        call(&json!({ "method": method, "url": url, "headers": map, "body": body }))
    }

    fn fetch_public(&self, url: &str) -> Result<Vec<u8>, HttpError> {
        let response = call(&json!({ "method": "PUBLIC", "url": url }))?;
        if response.status / 100 != 2 {
            return Err(HttpError::Other(format!("HTTP {}", response.status)));
        }
        Ok(response.body)
    }
}
