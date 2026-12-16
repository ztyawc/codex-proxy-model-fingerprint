# Codex Proxy 模型指纹检测

在 [Codex Proxy RS 3.65.0](https://github.com/zyycn/codex-proxy-rs/tree/v3.65.0) 的「账号管理」页面，点击目标账号「更多」右侧的「检测指纹」，选择模型和计费密钥，即可查看与参考库中模型的匹配程度。

**v0.2.0** 默认并发采集三份样本，始终使用选中的账号和模型。可以在插件设置里把「采样并发数」调为 2 或 1。每轮检测会消耗所选密钥的额度。指纹在本机比对，结果仅供参考，无法证明模型身份或衡量推理能力。

## 构建与安装

先按[构建说明](examples/fingerprint/README.md#构建)准备 Linux 构建环境。在仓库根目录用以下命令打包。目标架构应与部署服务器一致。

```bash
# Linux ARM64
rustup target add aarch64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint aarch64-unknown-linux-gnu

# Linux AMD64
rustup target add x86_64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint x86_64-unknown-linux-gnu
```

这些命令使用 `cargo-zigbuild` 和 Zig。构建产物与 SHA-256 校验文件会写入 `dist/`。

- **首次安装**请按 [Docker 部署步骤](examples/fingerprint/deploy/INSTALL.md#首次安装)上传插件并挂载配套管理端。管理端补丁只适用于 3.65.0。
- **从 0.1.0 升级**时，如果已有「检测指纹」按钮，在插件管理里上传新版插件包并切换版本即可。详见[升级与回退说明](examples/fingerprint/deploy/INSTALL.md)。

## 源码

| 目录 | 内容 |
| --- | --- |
| [backend](examples/fingerprint/backend) | Rust 插件、账号访问检查、并发采样、本地评分与测试 |
| [host](examples/fingerprint/host) | 账号操作按钮补丁、Vue 检测弹窗与接口调用 |
| [deploy](examples/fingerprint/deploy) | Docker Compose 挂载配置与安装说明 |
| [scripts/package-fingerprint](scripts/package-fingerprint) | 为目标平台构建插件与配套管理端 |

运行测试和查看采样机制请阅读[开发说明](examples/fingerprint/README.md)。

本项目基于 [Codex Proxy 插件示例](https://github.com/zyycn/codex-proxy-plugins) 和 [Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 开发，采用 [Apache-2.0](LICENSE) 许可。指纹比对使用 [Dubias](https://github.com/Ikaleio/dubias) 的 Rust SDK，构建时下载并校验 `lmfpd-data`，其[许可文件](examples/fingerprint/LICENSE-lmfpd-data)随源码提供。
