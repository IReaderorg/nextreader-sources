// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// Adapted from the public novel archive forms in IReader-extensions.

use super::{Definition, HostHttpRequest, INVALID, Operation, Site, Use, encode_query_component};
use nextreader_source_sdk::host::utilities;
use serde_json::Value;

/// Read the current public form in the same operation as submission. Keep
/// the page value local, with no redirects, account, persistent ID or cookies.
pub fn query(
    site: &impl Site, action: Operation<'_>, def: &Definition<'_>, base: &str,
    html: &str, pattern: &str, fields: &[(&str, &str)],
) -> Result<Value, String> {
    let values = utilities::captures(html, pattern, 1)?;
    let value = values.first().filter(|v| !v.is_empty() && v.len() <= 80
        && v.bytes().all(|c| c.is_ascii_alphanumeric())).ok_or(INVALID)?;
    let body = fields.iter().map(|(key, field)| {
        let v = if *key == "nonce" { value.as_str() } else { *field };
        format!("{key}={}", encode_query_component(v))
    }).collect::<Vec<_>>().join("&");
    let url = def.link(base, "/wp-admin/admin-ajax.php", Use::Page)?;
    let mut request = HostHttpRequest::post(url.clone(), &body);
    request.headers.insert("Content-Type".into(), "application/x-www-form-urlencoded".into());
    request.allow_redirects = false;
    request.use_cookies = false;
    site.headers(action, &mut request.headers)?;
    site.authorize(action, &mut request)?;
    if request.url != url || request.use_cookies || request.allow_redirects {
        return Err("source.permission".into());
    }
    let response = site.send(&request)?;
    def.check_response(&url, &response)?;
    let mut result: Value = serde_json::from_str(&response.body).map_err(|_| INVALID)?;
    if result["success"] != true || !result["data"].is_object() { return Err(INVALID.into()); }
    Ok(result["data"].take())
}

pub fn more(data: &Value, current: u32, last_field: &str) -> Result<bool, String> {
    let number = |value: &Value| value.as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok())).ok_or(INVALID);
    if number(&data["current_page"])? != u64::from(current) { return Err(INVALID.into()); }
    let last = number(&data[last_field])?;
    if current >= 100 && last > 100 { return Err("source.limit".into()); }
    Ok(last > u64::from(current))
}
