# Codex Proxy 模型指纹检测

在 [Codex Proxy RS 3.69.0](https://github.com/zyycn/codex-proxy-rs/tree/v3.69.0) 的「账号管理」页面，点击目标账号「更多」右侧的「检测指纹」，选择模型和计费密钥，即可查看与参考库中模型的匹配程度。

插件默认并发采集三份样本，始终使用选中的账号和模型。可以在插件设置里把「采样并发数」调为 2 或 1。每轮检测会消耗所选密钥的额度。指纹在本机比对，结果仅供参考，无法证明模型身份或衡量推理能力。

## 检查与发布

[GitHub Actions](https://github.com/ztyawc/codex-proxy-model-fingerprint/actions/workflows/upstream.yml) 每天北京时间 04:19 检查 [lmfpd](https://crates.io/crates/lmfpd) 的稳定版和 [lmfpd-data](https://www.npmjs.com/package/lmfpd-data) 的最新正式版。该任务只跟踪这两个依赖，CPR 版本适配需要单独验证。任一依赖升级时，插件补丁版本号加一。两个依赖一起更新也只发布一个版本。

工作流在 Linux ARM64 和 AMD64 上分别构建、测试，从安装包解出插件再跑会话测试。两边全部通过且主分支没有变化，才会提交版本文件、打标签并发布到 [Releases](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases)。发布包包括两种架构的插件、完整 ZIP 和 SHA-256 校验文件。已部署的网关需要在插件管理中手动升级。

在 Actions 中打开 **Fingerprint updates**，选择 **Run workflow**，分支选 `main`。

- 默认勾选「只构建和验证」，即使没有新版也会构建两个架构。可在运行页的 Artifacts 下载验证包，保留 7 天。
- 取消勾选后执行与定时任务相同的检查。没有新版时跳过构建和发布。构建或测试失败可在修复后重新运行，定时任务也会再次检查。如果提交和标签已推送、发布中断，主分支仍在该提交时可自动续发。

如果长期没有仓库活动，GitHub 可能会[暂停公开仓库的定时任务](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)。届时可在工作流页面选择 **Enable workflow**。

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

- **首次安装**请按 [Docker 部署步骤](examples/fingerprint/deploy/INSTALL.md#首次安装)上传插件并挂载配套管理端。管理端补丁只适用于 3.69.0。
- **从旧版 CPR 升到 3.69.0** 请下载对应架构的完整 ZIP，按[跨版本升级步骤](examples/fingerprint/deploy/INSTALL.md#从旧版-cpr-升级)重新挂载页面并切换插件版本。仅更新插件无法在原版页面上添加按钮。
- **已挂载 3.69.0 配套管理端** 时，在插件管理里上传新版插件包、切换版本并确认已启用即可。

仍使用旧版 CPR 时，请保留匹配的插件和管理端。CPR 3.68.1 对应 [v0.4.0](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.4.0)，CPR 3.67.0 对应 [v0.3.2](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.3.2)，CPR 3.65.0 对应 [v0.2.2](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.2.2)。

## 源码

| 目录 | 内容 |
| --- | --- |
| [backend](examples/fingerprint/backend) | Rust 插件、账号访问检查、并发采样、本地评分与测试 |
| [host](examples/fingerprint/host) | 账号操作按钮补丁、Vue 检测弹窗与接口调用 |
| [deploy](examples/fingerprint/deploy) | Docker Compose 挂载配置与安装说明 |
| [scripts/package-fingerprint](scripts/package-fingerprint) | 为目标平台构建插件与配套管理端 |

运行测试和查看采样机制请阅读[开发说明](examples/fingerprint/README.md)。

本项目基于 [Codex Proxy 插件示例](https://github.com/zyycn/codex-proxy-plugins) 和 [Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 开发，采用 [Apache-2.0](LICENSE) 许可。指纹比对使用 [Dubias](https://github.com/Ikaleio/dubias) 的 Rust SDK，构建时下载并校验 `lmfpd-data`，其[许可文件](examples/fingerprint/LICENSE-lmfpd-data)随源码提供。
