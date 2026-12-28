//! 注册独立管理页面、目录查询与三步并发采样

mod catalog;
pub mod detection;
pub mod sampling;

use futures_util::future::try_join_all;
use gateway_plugin_sdk::{
    call::management::{
        ManagementPage, ManagementRegistration, ManagementRequest, ManagementResource,
        ManagementResponse, ManagementRoute,
    },
    client::{ComposedPlugin, HostClient, PluginBuilder, TypedCall, TypedReply},
};
use lmfpd::{Challenge, Detector, Output};
use sampling::Probe;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::Semaphore;

pub const MANIFEST: &[u8] = include_bytes!("../../plugin.json");
const ROUTE: &str = "model-fingerprint/v1/sample";
const JSON: &str = "application/json";
const COUNT: usize = 3;
const MAX_ROUNDS: usize = 32;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Invalid,
    Expired,
    Access,
    Busy,
    Upstream,
    Timeout,
    Incomplete,
    Internal,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default = "default_parallelism")]
    parallelism: usize,
}

fn default_parallelism() -> usize {
    COUNT
}

struct Sample {
    challenge: Challenge,
    output: Option<Output>,
}

struct Round {
    target: Probe,
    samples: Vec<Sample>,
    parallelism: usize,
    step: usize,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

impl Round {
    // 一次取齐本批次。固定写回原位置，回复先后顺序不会影响评分
    async fn collect(&mut self, host: &HostClient) -> Result<(), Failure> {
        let missing = self.samples.iter().filter(|s| s.output.is_none()).count();
        if missing == 0 {
            return Ok(());
        }
        self.target.check_access(host).await?;
        let target = &self.target;
        let pending = self
            .samples
            .iter_mut()
            .filter(|s| s.output.is_none())
            .take(self.parallelism);
        try_join_all(pending.map(|sample| async move {
            sample.output = target.execute(host, &sample.challenge).await?;
            Ok::<_, Failure>(())
        }))
        .await?;

        let remaining = self.samples.iter().filter(|s| s.output.is_none()).count();
        if remaining == missing {
            return Err(Failure::Busy);
        }
        if missing - remaining < self.parallelism.min(missing) {
            // 部分请求被并发上限拦下，保留已收到的样本，余下的按次串行补齐
            self.parallelism = 1;
        }
        Ok(())
    }
}

struct Rounds {
    parallelism: usize,
    capacity: Arc<Semaphore>,
    pending: Mutex<HashMap<String, Round>>,
}

impl Rounds {
    fn new(parallelism: usize) -> Self {
        Self {
            parallelism,
            capacity: Arc::new(Semaphore::new(MAX_ROUNDS)),
            pending: Mutex::default(),
        }
    }

    fn take(&self, mut target: Probe) -> Result<Round, Failure> {
        if let Some(token) = target.next.take() {
            let mut pending = self.pending.lock().map_err(|_| Failure::Internal)?;
            if pending
                .get(&token)
                .is_none_or(|round| round.target != target)
            {
                return Err(Failure::Expired);
            }
            return pending.remove(&token).ok_or(Failure::Expired);
        }
        let permit = self
            .capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| Failure::Busy)?;
        Ok(Round {
            target,
            samples: lmfpd::generate_challenges(COUNT)
                .map_err(|_| Failure::Internal)?
                .into_iter()
                .map(|challenge| Sample {
                    challenge,
                    output: None,
                })
                .collect(),
            parallelism: self.parallelism,
            step: 0,
            _permit: permit,
        })
    }

    // 每个挑战的 ID 含独立的 UUID v4，作为一次性续接凭证；中断后五分钟自动释放
    fn save(self: &Arc<Self>, token: String, round: Round) -> Result<(), Failure> {
        self.pending
            .lock()
            .map_err(|_| Failure::Internal)?
            .insert(token.clone(), round);
        let rounds = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(300)).await;
            if let Some(rounds) = rounds.upgrade()
                && let Ok(mut pending) = rounds.pending.lock()
            {
                pending.remove(&token);
            }
        });
        Ok(())
    }

    async fn handle(
        self: Arc<Self>,
        detector: Arc<Detector>,
        call: TypedCall<ManagementRequest>,
    ) -> Result<Value, Failure> {
        if call.request.method != "POST"
            || call.request.content_type.as_deref() != Some(JSON)
            || !call.request.query.is_empty()
        {
            return Err(Failure::Invalid);
        }
        if call.request.path != ROUTE {
            return catalog::query(&call.host, &call.request.path, &call.payload).await;
        }
        let mut round = self.take(Probe::parse(&call.payload)?)?;
        tokio::select! {
            biased;
            _ = call.cancellation.cancelled() => return Err(Failure::Timeout),
            result = round.collect(&call.host) => result?,
        }
        // 第三步返回报告，已预取的样本不再调用模型
        round.step += 1;
        if round.step < COUNT {
            let token = round.samples[round.step - 1].challenge.id.clone();
            self.save(token.clone(), round)?;
            return Ok(json!({"next": token}));
        }
        let outputs = round
            .samples
            .into_iter()
            .map(|s| s.output)
            .collect::<Option<Vec<_>>>()
            .ok_or(Failure::Busy)?;
        let report = tokio::task::spawn_blocking(move || detection::score(&detector, &outputs))
            .await
            .map_err(|_| Failure::Internal)?
            .map_err(|_| Failure::Internal)?;
        Ok(json!({"report": report}))
    }
}

pub fn plugin(configuration: &Value) -> Result<ComposedPlugin, Box<dyn std::error::Error>> {
    let settings = Settings::deserialize(configuration)?;
    if !(1..=COUNT).contains(&settings.parallelism) {
        return Err("parallelism must be between 1 and 3".into());
    }
    let detector = Arc::new(detection::load()?);
    let rounds = Arc::new(Rounds::new(settings.parallelism));
    let registration = ManagementRegistration {
        routes: [ROUTE, catalog::ACCOUNTS, catalog::KEYS, catalog::MODELS]
            .into_iter()
            .map(|path| ManagementRoute {
                method: "POST".into(),
                path: path.into(),
                request_content_types: vec![JSON.into()],
                response_content_types: vec![JSON.into()],
            })
            .collect(),
        resources: ["web/index.html", "web/app.js", "web/app.css"]
            .into_iter()
            .map(|path| ManagementResource {
                path: path.into(),
                public: false,
            })
            .collect(),
        pages: vec![ManagementPage {
            id: "fingerprint".into(),
            title: "模型指纹检测".into(),
            description: Some("选定账号和模型，在本机比对指纹".into()),
            entry: "web/index.html".into(),
            icon: None,
        }],
        callbacks: vec![],
    };
    Ok(PluginBuilder::from_json(MANIFEST)?
        .management(registration, move |call| {
            let rounds = rounds.clone();
            let detector = detector.clone();
            async move {
                let (status, result) = match rounds.handle(detector, call).await {
                    Ok(value) => (200, value),
                    Err(error) => {
                        let status = match error {
                            Failure::Invalid => 400,
                            Failure::Access => 403,
                            Failure::Expired => 409,
                            Failure::Busy => 429,
                            Failure::Timeout => 504,
                            Failure::Upstream | Failure::Incomplete => 502,
                            Failure::Internal => 500,
                        };
                        (status, json!({"error": error}))
                    }
                };
                Ok(TypedReply::new(ManagementResponse {
                    status,
                    content_type: JSON.into(),
                    headers: vec![],
                })
                .with_payload(result.to_string().into_bytes()))
            }
        })?
        .build()?)
}
