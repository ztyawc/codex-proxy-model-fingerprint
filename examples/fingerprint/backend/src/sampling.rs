//! 由宿主校验访问范围并通过选定账号发送一次固定格式的探针

use crate::Failure;
use gateway_plugin_sdk::{
    ErrorCode, PluginFault, SendState,
    call::{
        data::AccessQuery,
        host::{MODEL_EXECUTE, ModelEventBatch, ModelExecuteRequest, ModelOperation},
        model::{CanonicalEvent, FinishReason},
    },
    client::HostClient,
};
use lmfpd::{Challenge, Output};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Probe {
    pub account_id: String,
    pub provider: String,
    pub model: String,
    pub client_key_id: String,
    pub next: Option<String>,
}

impl Probe {
    pub fn parse(payload: &[u8]) -> Result<Self, Failure> {
        if payload.len() > 4096 {
            return Err(Failure::Invalid);
        }
        let probe: Self = serde_json::from_slice(payload).map_err(|_| Failure::Invalid)?;
        for field in [
            &probe.account_id,
            &probe.provider,
            &probe.model,
            &probe.client_key_id,
        ]
        .into_iter()
        .chain(probe.next.as_ref())
        {
            if field.is_empty()
                || field.len() > 256
                || field != field.trim()
                || field.contains(char::is_control)
            {
                return Err(Failure::Invalid);
            }
        }
        Ok(probe)
    }

    pub fn request(&self) -> ModelExecuteRequest {
        ModelExecuteRequest {
            client_key_id: Some(self.client_key_id.clone()),
            model: self.model.clone(),
            protocol: "openai".into(),
            operation: ModelOperation::Generate,
            provider: Some(self.provider.clone()),
            account_id: Some(self.account_id.clone()),
            previous_response_id: None,
        }
    }

    pub(crate) async fn check_access(&self, host: &HostClient) -> Result<(), Failure> {
        let access = host
            .check_access(AccessQuery {
                client_key_id: self.client_key_id.clone(),
                account_ids: vec![self.account_id.clone()],
                upstream_model: Some(self.model.clone()),
            })
            .await
            .map_err(host_error)?;
        if access.client_key_id != self.client_key_id
            || !matches!(&access.accounts[..], [item] if item.allowed && item.account_id == self.account_id)
        {
            return Err(Failure::Access);
        }

        Ok(())
    }

    // 仅本地准入阶段确认没有发送的并发冲突返回 None，保留原挑战供下次续接
    pub(crate) async fn execute(
        &self,
        host: &HostClient,
        challenge: &Challenge,
    ) -> Result<Option<Output>, Failure> {
        let body = json!({
            "model": self.model,
            "input": [{"role": "user", "content": challenge.prompt}],
            "store": false,
            "stream": true,
        });
        let reply = match host
            .call(
                MODEL_EXECUTE,
                serde_json::to_value(self.request()).map_err(|_| Failure::Internal)?,
                body.to_string().into_bytes(),
            )
            .await
        {
            Ok(reply) => reply,
            Err(error) => {
                let fault = error.into_plugin_fault();
                if concurrency_refusal(&fault) {
                    return Ok(None);
                }
                return Err(host_error(fault));
            }
        };
        let batch = ModelEventBatch::decode(&reply.payload).map_err(|_| Failure::Incomplete)?;
        let text = read_text(batch.events.into_iter().flat_map(|event| event.facts))?;
        Ok(Some(Output {
            text,
            expected_count: challenge.expected_count,
        }))
    }
}

pub fn read_text(events: impl IntoIterator<Item = CanonicalEvent>) -> Result<String, Failure> {
    let mut text = String::new();
    let mut completed = false;
    for event in events {
        match event {
            CanonicalEvent::TextDelta { text: delta, .. }
                if !completed && text.len() + delta.len() <= 32768 =>
            {
                text.push_str(&delta)
            }
            CanonicalEvent::Completed {
                reason: FinishReason::Stop,
                ..
            } if !completed => completed = true,
            CanonicalEvent::TextDelta { .. } | CanonicalEvent::Completed { .. } => {
                return Err(Failure::Incomplete);
            }
            _ => {}
        }
    }
    if !completed || text.trim().is_empty() {
        return Err(Failure::Incomplete);
    }
    Ok(text)
}

fn concurrency_refusal(fault: &PluginFault) -> bool {
    let Some(details) = fault.details.as_ref() else {
        return false;
    };
    fault.code == ErrorCode::Capacity
        && fault.send_state == SendState::NotSent
        && fault.http_status.is_none()
        && details.get("provider").is_none()
        && matches!(
            details.get("kind").and_then(serde_json::Value::as_str),
            Some(
                "key_concurrency_limited"
                    | "account_capacity_unavailable"
                    | "concurrency_queue_full"
                    | "concurrency_queue_timeout"
            )
        )
}

// 不把上游错误正文、鉴权信息或原始回答返回给浏览器
pub(crate) fn host_error(error: PluginFault) -> Failure {
    match error.code {
        ErrorCode::PermissionDenied => Failure::Access,
        ErrorCode::Capacity => Failure::Busy,
        ErrorCode::Timeout | ErrorCode::Cancelled => Failure::Timeout,
        _ => Failure::Upstream,
    }
}
