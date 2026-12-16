//! 仅加载内置参考库，评分时不向网络发送样本

use lmfpd::{Decision, Detector, LoadOptions, Output};
use ruzstd::decoding::StreamingDecoder;
use serde::Serialize;
use std::{fs, io};

const BANK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundle.json"));
const DETECTOR: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/detector.zst"));

// 随二进制保留内置数据集的版权与许可
#[used]
static DATA_LICENSE: &str = include_str!("../../LICENSE-lmfpd-data");

pub fn load() -> Result<Detector, Box<dyn std::error::Error>> {
    // SDK 的本地入口接受目录；读取后立刻销毁临时文件
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("unified_bank.json"), BANK)?;
    let mut file = fs::File::create(dir.path().join("shared_detector.bin"))?;
    io::copy(&mut StreamingDecoder::new(DETECTOR)?, &mut file)?;
    drop(file);
    Ok(Detector::load(&LoadOptions {
        sources: vec![
            dir.path()
                .to_str()
                .ok_or("invalid temporary path")?
                .to_owned(),
        ],
        ..LoadOptions::default()
    })?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub decision: Decision,
    pub used: usize,
    pub bank: String,
    pub candidates: Vec<Candidate>,
}

#[derive(Serialize)]
pub struct Candidate {
    pub name: String,
    pub probability: Option<f64>,
}

pub fn score(detector: &Detector, samples: &[Output]) -> Result<Report, lmfpd::Error> {
    let analysis = detector.analyze(samples, false)?;
    let scored = analysis.decision == Decision::Scored;
    Ok(Report {
        decision: analysis.decision,
        used: analysis.used_outputs,
        bank: detector.built_at().to_owned(),
        candidates: analysis
            .results
            .into_iter()
            .take(3)
            .map(|item| Candidate {
                name: item.display_name,
                probability: if scored { item.probability } else { None },
            })
            .collect(),
    })
}
