//! 参数、文本事件与参考库的回归检查

use codex_proxy_model_fingerprint::{
    Failure, detection,
    sampling::{Probe, read_text},
};
use gateway_plugin_sdk::call::model::{CanonicalEvent, FinishReason};
use lmfpd::{Decision, Output};
use serde_json::json;

#[test]
fn no_optional_target_or_custom_input() {
    let valid = json!({"accountId":"B","provider":"openai","clientKeyId":"key","model":"model"});
    for field in ["accountId", "provider", "clientKeyId", "model"] {
        let mut bad = valid.clone();
        bad[field] = json!(" ");
        assert!(matches!(
            Probe::parse(bad.to_string().as_bytes()),
            Err(Failure::Invalid)
        ));
        bad.as_object_mut().unwrap().remove(field);
        assert!(Probe::parse(bad.to_string().as_bytes()).is_err());
    }
    for field in ["input", "apiKey", "baseUrl"] {
        let mut extra = valid.clone();
        extra[field] = json!("custom");
        assert!(Probe::parse(extra.to_string().as_bytes()).is_err());
    }
    assert!(Probe::parse(&vec![b' '; 4097]).is_err());
}

fn delta(text: &str) -> CanonicalEvent {
    CanonicalEvent::TextDelta {
        index: 0,
        text: text.into(),
    }
}

fn completed(reason: FinishReason) -> CanonicalEvent {
    CanonicalEvent::Completed {
        id: "resp".into(),
        model: None,
        reason,
    }
}

#[test]
fn only_accept_complete_text_without_reasoning() {
    let text = read_text([
        CanonicalEvent::ReasoningDelta {
            index: 0,
            text: "not part of the answer".into(),
        },
        delta("1, "),
        delta("2"),
        completed(FinishReason::Stop),
    ])
    .unwrap();
    assert_eq!(text, "1, 2");
    assert_eq!(read_text([delta("1")]), Err(Failure::Incomplete));
    assert_eq!(
        read_text([delta("1"), completed(FinishReason::Length)]),
        Err(Failure::Incomplete)
    );
    assert_eq!(
        read_text([completed(FinishReason::Stop)]),
        Err(Failure::Incomplete)
    );
    assert_eq!(
        read_text([delta(&"x".repeat(32769)), completed(FinishReason::Stop)]),
        Err(Failure::Incomplete)
    );
}

#[test]
fn insufficient_samples_never_get_confidence() {
    let detector = detection::load().unwrap();
    let reference: serde_json::Value =
        serde_json::from_str(include_str!("../../reference.json")).unwrap();
    assert_eq!(detector.built_at(), reference["built_at"].as_str().unwrap());
    let mut samples = vec![
        Output {
            text: "sorry".into(),
            expected_count: 300
        };
        3
    ];
    let empty = detection::score(&detector, &samples).unwrap();
    assert_eq!(empty.used, 0);
    assert!(empty.candidates.is_empty());
    samples[0].text = (0..300)
        .map(|i| ((i * 71 + 13) % 487).to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let partial = detection::score(&detector, &samples).unwrap();
    assert_eq!(partial.decision, Decision::Partial);
    assert_eq!(partial.used, 1);
    assert!(!partial.candidates.is_empty());
    assert!(
        partial
            .candidates
            .iter()
            .all(|item| item.probability.is_none())
    );
}
