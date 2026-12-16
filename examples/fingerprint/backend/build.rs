//! 构建时校验并嵌入指定版本的指纹库，运行时无需联网下载

use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../prepare-data.sh");
    println!("cargo:rerun-if-changed=../LICENSE-lmfpd-data");
    println!("cargo:rerun-if-env-changed=LMFPD_DATA_TGZ");
    if let Ok(path) = env::var("LMFPD_DATA_TGZ") {
        println!("cargo:rerun-if-changed={path}");
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let status = Command::new("bash")
        .arg("../prepare-data.sh")
        .arg(output)
        .status()
        .expect("cannot run prepare-data.sh");
    assert!(status.success(), "failed to prepare lmfpd-data");
}
