//! 模型指纹检测的独立进程入口

use codex_proxy_model_fingerprint::{MANIFEST, plugin};
use gateway_plugin_sdk::{
    Manifest,
    client::{PluginSession, SessionConfig, SessionError},
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = Manifest::from_author_slice(MANIFEST)?;
    let session = PluginSession::accept(
        tokio::io::stdin(),
        tokio::io::stdout(),
        SessionConfig::default(),
    )
    .await?;
    let handshake = session.handshake();
    if handshake.plugin_id != manifest.plugin_id()? || handshake.contributes != manifest.contributes
    {
        return Err(SessionError::Handshake.into());
    }
    let handler = plugin(&handshake.configuration)?;
    session.run(handler).await?;
    Ok(())
}
