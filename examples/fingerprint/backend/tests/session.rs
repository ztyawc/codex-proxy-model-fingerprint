//! 启动真实插件进程并通过公开协议验证每一次模型回调

use codex_proxy_model_fingerprint::MANIFEST;
use gateway_plugin_sdk::{
    CallContext, ErrorCode, Frame, Handshake, Manifest, Message, PROTOCOL_VERSION, PluginFault,
    ResolvedCallBudgets, SendState, Stage,
    call::{
        data::ACCESS_CHECK,
        host::{MODEL_EXECUTE, ModelEventBatch},
        model::{CanonicalEvent, ExecutionEvent, FinishReason},
    },
    client::{read_frame, write_frame},
};
use serde_json::{Value, json};
use std::{process::Stdio, time::Duration};
use tokio::process::{Child, Command};

struct Host {
    child: Child,
    timeout_ms: u64,
    id: u64,
    requests: usize,
    allowed: bool,
    wait_for: usize,
    accepted: Vec<String>,
    reject: Vec<PluginFault>,
}

impl Host {
    async fn start(configuration: Value) -> Self {
        // 也可指定运行器，在本机验证跨架构安装包中解出的二进制
        let executable = std::env::var_os("FINGERPRINT_TEST_BIN")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_codex-proxy-model-fingerprint").into());
        let child = Command::new(executable)
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut host = Self {
            child,
            timeout_ms: 0,
            id: 1,
            requests: 0,
            allowed: true,
            wait_for: 1,
            accepted: Vec::new(),
            reject: Vec::new(),
        };
        let manifest = Manifest::from_author_slice(MANIFEST).unwrap();
        host.send(Frame::control(Message::Hello {
            handshake: Handshake {
                protocol_version: PROTOCOL_VERSION,
                artifact_sha256: "a".repeat(64),
                plugin_id: manifest.plugin_id().unwrap(),
                instance_id: "test".into(),
                generation: 1,
                incarnation: "session".into(),
                configuration,
                contributes: manifest.contributes,
            },
        }))
        .await;
        let Message::Ready { call_budgets, .. } = host.receive().await.message else {
            panic!("握手失败")
        };
        host.timeout_ms = ResolvedCallBudgets::resolve(&call_budgets)
            .unwrap()
            .budget(Stage::Management)
            .as_millis()
            .try_into()
            .unwrap();
        host
    }

    async fn send(&mut self, frame: Frame) {
        write_frame(self.child.stdin.as_mut().unwrap(), &frame)
            .await
            .unwrap();
    }

    async fn receive(&mut self) -> Frame {
        tokio::time::timeout(
            Duration::from_secs(15),
            read_frame(self.child.stdout.as_mut().unwrap()),
        )
        .await
        .unwrap()
        .unwrap()
    }

    async fn probe(&mut self, body: &Value) -> (u64, Value) {
        self.route("model-fingerprint/v1/sample", body).await
    }

    async fn route(&mut self, path: &str, body: &Value) -> (u64, Value) {
        let id = self.id;
        self.id += 2;
        self.send(Frame {
            message: Message::Call {
                id, method: "management.handle".into(),
                context: CallContext {
                    request: None, call_id: id, instance_id: "test".into(), generation: 1,
                    incarnation: "session".into(), stage: Stage::Management,
                    timeout_ms: self.timeout_ms, resource_stream: false,
                    resource_scope_id: "test".into(), request_id: None, attempt_id: None,
                    account_id: None, credential_revision: None,
                },
                params: json!({"method":"POST","path":path,"query":"","content_type":"application/json"}),
            },
            payload: body.to_string().into_bytes(),
        }).await;
        let mut held = Vec::new();
        loop {
            let frame = self.receive().await;
            match frame.message {
                Message::Suspend { .. } | Message::CallbackConsumed { .. } => {}
                Message::Resume { id, epoch } => {
                    self.send(Frame::control(Message::Resumed { id, epoch }))
                        .await
                }
                Message::Callback {
                    id: cb,
                    parent_id,
                    method,
                    params,
                } => {
                    assert_eq!(parent_id, id);
                    let data: Value = serde_json::from_slice(&frame.payload).unwrap();
                    let (result, payload) = self.callback(&method, params, &data);
                    let response = Frame {
                        message: Message::Result { id: cb, result },
                        payload,
                    };
                    if method == ACCESS_CHECK {
                        self.send(response).await;
                        continue;
                    }
                    if let Some(error) = self.reject.pop() {
                        held.push(Frame::control(Message::Error { id: cb, error }));
                    } else {
                        self.accepted
                            .push(data["input"][0]["content"].as_str().unwrap().into());
                        held.push(response);
                    }
                    // 在收齐同批回调前不响应，并以反序返回，防止串行实现误通过
                    if held.len() == self.wait_for {
                        for response in held.drain(..).rev() {
                            self.send(response).await;
                        }
                    }
                }
                Message::Result {
                    id: response_id,
                    result,
                } => {
                    assert_eq!(response_id, id);
                    return (
                        result["status"].as_u64().unwrap(),
                        serde_json::from_slice(&frame.payload).unwrap(),
                    );
                }
                _ => panic!("意外的 RPC 消息"),
            }
        }
    }

    fn callback(&mut self, method: &str, params: Value, data: &Value) -> (Value, Vec<u8>) {
        if method == ACCESS_CHECK {
            assert_eq!(
                data,
                &json!({"client_key_id":"billing","account_ids":["B"],"upstream_model":"model"})
            );
            let access = json!({"schema_version":1,"client_key_id":"billing","accounts":[{"account_id":"B","allowed":self.allowed}]});
            return (json!({}), access.to_string().into_bytes());
        }
        assert_eq!(method, MODEL_EXECUTE);
        assert!(self.allowed);
        self.requests += 1;
        assert_eq!(params["account_id"], "B");
        assert_eq!(params["provider"], "openai");
        assert_eq!(params["client_key_id"], "billing");
        assert_eq!(params["model"], "model");
        assert_eq!(data["model"], "model");
        assert_eq!(data["store"], false);
        let prompt = data["input"][0]["content"].as_str().unwrap();
        let count = (292..=332)
            .find(|n| prompt.contains(&n.to_string()))
            .unwrap();
        let text = (0..count)
            .map(|i| ((i * 71 + 13) % 487).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let event = ExecutionEvent {
            facts: vec![
                CanonicalEvent::TextDelta { index: 0, text },
                CanonicalEvent::Completed {
                    id: "resp".into(),
                    model: None,
                    reason: FinishReason::Stop,
                },
            ],
            ..Default::default()
        };
        let payload = ModelEventBatch {
            events: vec![event],
        }
        .encode()
        .unwrap();
        (json!({"request_id":"req","events":1}), payload)
    }
}

#[tokio::test]
async fn three_probes_are_pinned_and_continuations_cannot_be_reused_or_redirected() {
    let mut host = Host::start(json!({})).await;
    let mut probe = request();
    host.allowed = false;
    assert_eq!(host.probe(&probe).await, (403, json!({"error":"access"})));
    assert_eq!(host.requests, 0);
    host.allowed = true;
    host.wait_for = 3;
    let (status, first) = host.probe(&probe).await;
    assert_eq!(status, 200);
    assert!(first["next"].is_string());
    assert_eq!(host.requests, 3);
    probe["next"] = first["next"].clone();
    for field in ["accountId", "model", "clientKeyId", "provider"] {
        let mut changed = probe.clone();
        changed[field] = json!("other");
        assert_eq!(host.probe(&changed).await.0, 409);
    }
    let (status, second) = host.probe(&probe).await;
    assert_eq!(status, 200);
    assert_eq!(host.probe(&probe).await.0, 409);
    probe["next"] = second["next"].clone();
    let (status, last) = host.probe(&probe).await;
    assert_eq!(status, 200);
    assert_eq!(host.requests, 3);
    assert_eq!(last["report"]["used"], 3);
    assert_eq!(last["report"]["decision"], "scored");
    assert_eq!(last["report"]["candidates"].as_array().unwrap().len(), 3);
    assert!(last.get("next").is_none());
}

fn request() -> Value {
    json!({"clientKeyId":"billing","provider":"openai","model":"model","accountId":"B"})
}

async fn check_batches(host: &mut Host, batches: [usize; 3]) {
    let mut probe = request();
    for (step, count) in batches.into_iter().enumerate() {
        host.wait_for = count.max(1);
        let before = host.requests;
        let (status, response) = host.probe(&probe).await;
        assert_eq!(status, 200);
        assert_eq!(host.requests - before, count);
        if step < 2 {
            assert!(response["next"].is_string());
            probe["next"] = response["next"].clone();
        } else {
            assert_eq!(response["report"]["used"], 3);
        }
    }
    assert_eq!(host.accepted.len(), 3);
    host.accepted.sort();
    host.accepted.dedup();
    assert_eq!(host.accepted.len(), 3);
}

#[tokio::test]
async fn parallelism_changes_the_batch_size_only() {
    for (width, batches) in [(1, [1, 1, 1]), (2, [2, 1, 0]), (3, [3, 0, 0])] {
        let mut host = Host::start(json!({"parallelism":width})).await;
        check_batches(&mut host, batches).await;
    }
}

fn capacity(kind: &str) -> PluginFault {
    let mut fault = PluginFault::new(ErrorCode::Capacity, "internal details");
    fault.details = Some(json!({"kind":kind}));
    fault
}

#[tokio::test]
async fn only_missing_probes_are_deferred_after_local_concurrency_refusal() {
    let mut host = Host::start(json!({})).await;
    host.reject = vec![
        capacity("key_concurrency_limited"),
        capacity("account_capacity_unavailable"),
    ];
    check_batches(&mut host, [3, 1, 1]).await;
}

#[tokio::test]
async fn capacity_failures_do_not_trigger_blind_retries() {
    let mut sent = capacity("key_concurrency_limited");
    sent.send_state = SendState::Sent;
    let mut ambiguous = capacity("concurrency_queue_timeout");
    ambiguous.send_state = SendState::Ambiguous;
    let mut provider = capacity("account_capacity_unavailable");
    provider.details.as_mut().unwrap()["provider"] = json!({});
    let mut host = Host::start(json!({})).await;
    host.wait_for = 3;
    for faults in [
        vec![sent],
        vec![ambiguous],
        vec![provider],
        vec![capacity("rate_limited")],
        vec![capacity("key_concurrency_limited"); 3],
    ] {
        host.reject = faults;
        assert_eq!(host.probe(&request()).await, (429, json!({"error":"busy"})));
    }
}

#[test]
fn invalid_parallelism_is_rejected() {
    for width in [json!(0), json!(4), json!("3"), json!(1.5), json!(null)] {
        assert!(codex_proxy_model_fingerprint::plugin(&json!({"parallelism":width})).is_err());
    }
}

#[tokio::test]
async fn invalid_directory_requests_never_dispatch_to_the_host() {
    let mut host = Host::start(json!({})).await;
    for (route, data) in [
        ("accounts", json!({"page":0})),
        ("accounts", json!({"page":1,"url":"unused"})),
        ("keys", json!({"limit":1000})),
        ("models", json!({"accountId":"","refresh":true})),
        (
            "models",
            json!({"accountId":"a","refresh":true,"provider":"unused"}),
        ),
        ("unknown", json!({})),
    ] {
        let path = format!("model-fingerprint/v1/{route}");
        assert_eq!(
            host.route(&path, &data).await,
            (400, json!({"error":"invalid"}))
        );
    }
}
