//! 提供账号、计费密钥选项和指定账号的模型目录，按需刷新上游模型

use crate::{Failure, JSON};
use gateway_plugin_sdk::{
    call::{
        host::KeyListRequest,
        middleware::{MiddlewareHeader, http::Version},
    },
    client::{HostClient, HttpBody, HttpFrame, HttpRequest},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

pub const ACCOUNTS: &str = "model-fingerprint/v1/accounts";
pub const KEYS: &str = "model-fingerprint/v1/keys";
pub const MODELS: &str = "model-fingerprint/v1/models";

#[derive(Deserialize)]
struct Envelope<T> {
    code: u16,
    data: T,
}

// 只分派到下方固定的管理路径，不接收外部 URL、请求头或管理凭据
async fn admin<T: DeserializeOwned>(
    host: &HostClient,
    uri: String,
    body: Option<Value>,
) -> Result<T, Failure> {
    let (method, headers, body) = match body {
        Some(value) => (
            "POST",
            vec![MiddlewareHeader {
                name: "content-type".into(),
                value: JSON.as_bytes().to_vec(),
            }],
            HttpBody::from_bytes(value.to_string().into_bytes()),
        ),
        None => ("GET", vec![], HttpBody::empty()),
    };
    let mut response = host
        .dispatch_http(HttpRequest {
            settings: Value::Null,
            method: method.into(),
            uri,
            version: Version::Http11,
            headers,
            timeout_ms: None,
            body,
        })
        .await
        .map_err(crate::sampling::host_error)?;
    if response.status != 200 {
        let _ = response.body.close().await;
        return Err(match response.status {
            401 | 403 => Failure::Access,
            429 => Failure::Busy,
            _ => Failure::Upstream,
        });
    }
    let mut data = Vec::new();
    loop {
        match response.body.read().await {
            Ok(Some(HttpFrame::Data(bytes))) if data.len() + bytes.len() <= 8 * 1024 * 1024 => {
                data.extend(bytes)
            }
            Ok(Some(HttpFrame::Trailers(_))) => (),
            Ok(None) => break,
            _ => {
                let _ = response.body.close().await;
                return Err(Failure::Upstream);
            }
        }
    }
    let envelope: Envelope<T> = serde_json::from_slice(&data).map_err(|_| Failure::Upstream)?;
    if envelope.code != 200 {
        return Err(Failure::Upstream);
    }
    Ok(envelope.data)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageRequest {
    page: u32,
}

#[derive(Deserialize)]
struct Accounts {
    items: Vec<Account>,
    page: Page,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    page: u32,
    total_pages: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    id: String,
    name: String,
    email: Option<String>,
    provider: String,
    enabled: bool,
    model_access: ModelAccess,
}

#[derive(Serialize, Deserialize)]
struct ModelAccess {
    mode: Mode,
    models: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    All,
    Allowlist,
    Denylist,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeysRequest {
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModelsRequest {
    account_id: String,
    refresh: bool,
}

#[derive(Deserialize)]
struct Models {
    models: Vec<Model>,
}

#[derive(Serialize, Deserialize)]
struct Model {
    id: String,
    label: String,
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    if body.len() > 4096 {
        return Err(Failure::Invalid);
    }
    serde_json::from_slice(body).map_err(|_| Failure::Invalid)
}

pub async fn query(host: &HostClient, path: &str, body: &[u8]) -> Result<Value, Failure> {
    match path {
        ACCOUNTS => {
            let PageRequest { page } = parse(body)?;
            if page == 0 {
                return Err(Failure::Invalid);
            }
            let data: Accounts = admin(
                host,
                format!("/api/admin/accounts?page={page}&pageSize=50"),
                None,
            )
            .await?;
            if data.page.page != page {
                return Err(Failure::Upstream);
            }
            Ok(json!({"items":data.items,"more":page < data.page.total_pages}))
        }
        KEYS => {
            let KeysRequest { cursor } = parse(body)?;
            let result = host
                .list_keys(KeyListRequest { cursor, limit: 100 })
                .await
                .map_err(crate::sampling::host_error)?;
            let keys: Vec<_> = result
                .keys
                .into_iter()
                .filter(|k| k.enabled)
                .map(|k| json!({"id":k.id,"name":k.name}))
                .collect();
            Ok(json!({"items":keys,"cursor":result.next_cursor}))
        }
        MODELS => {
            let ModelsRequest {
                account_id,
                refresh,
            } = parse(body)?;
            if account_id.is_empty()
                || account_id.len() > 256
                || account_id.trim() != account_id
                || account_id.contains(char::is_control)
            {
                return Err(Failure::Invalid);
            }
            let models: Models = if refresh {
                admin(
                    host,
                    "/api/admin/accounts/models/refresh".into(),
                    Some(json!({"accountId":account_id})),
                )
                .await?
            } else {
                let query = form_urlencoded::Serializer::new(String::new())
                    .append_pair("accountId", &account_id)
                    .finish();
                admin(host, format!("/api/admin/accounts/models?{query}"), None).await?
            };
            Ok(json!({"models":models.models}))
        }
        _ => Err(Failure::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_projection_drops_unrelated_fields() {
        let account: Account = serde_json::from_value(json!({
            "id":"a","name":"A","email":null,"provider":"openai","enabled":true,
            "modelAccess":{"mode":"allowlist","models":["m"]},
            "outboundProxyEndpoint":"private","errorMessage":"private","notes":"private"
        }))
        .unwrap();
        let data = serde_json::to_value(account).unwrap();
        assert_eq!(data["modelAccess"]["models"], json!(["m"]));
        assert!(!data.to_string().contains("private"));
    }
}
