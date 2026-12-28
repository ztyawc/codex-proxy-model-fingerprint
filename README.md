# Codex Proxy 模型指纹检测

在 [Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 的 **插件 → 模型指纹检测** 中，选择账号、该账号提供的模型和计费密钥，点击「开始检测」。插件向指定账号采集三份样本，在网关本机比对指纹，列出最多三个候选模型。结果只表示与内置参考库的相对匹配程度，无法证明模型身份或衡量推理能力。

从 v0.6.0 起，中文检测页面和后端一起装进一个插件包，使用官方管理端的扩展页。账号行上的「检测指纹」按钮已移除。升级 CPR 时无需为这个按钮重编管理端或挂载静态文件。

## 安装与升级

已在官方 [CPR 3.70.0](https://github.com/zyycn/codex-proxy-rs/tree/v3.70.0) 上验证。插件声明支持 `>=3.70.0, <4.0.0`，需要插件协议 9 和管理能力 v2。后续版本还取决于宿主的插件接口、账号和模型目录接口是否兼容。

1. 从 [Releases](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/latest) 下载与网关架构匹配的 **.tar.gz**。Linux ARM64 选 `aarch64`，Linux AMD64 选 `x86_64`。无需解压。若仍挂载旧版管理端，请先按[迁移说明](examples/fingerprint/deploy/INSTALL.md#旧版管理端挂载)恢复官方页面。
2. 首次使用在「插件管理 → 安装插件」上传。已有插件在「模型指纹检测 → 手动安装版本」上传并切换，保留原配置。确认插件已启用。
3. 从侧栏「插件 → 模型指纹检测」或「插件管理 → 扩展页 → 打开页面」进入。选择账号后可手动刷新上游模型。

**每轮完整检测消耗三次模型请求的额度。** 打开页面、选择账号或刷新模型不会发起推理。默认并发 3，可在插件设置里将「采样并发数」降至 2 或 1。停止后续采样时，已发出的请求仍可能计费。

使用旧版 CPR 时，请保留配套的插件和管理端。

| CPR | 对应版本 |
| --- | --- |
| 3.69.0 | [v0.5.1](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.5.1) |
| 3.68.1 | [v0.4.0](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.4.0) |
| 3.67.0 | [v0.3.2](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.3.2) |
| 3.65.0 | [v0.2.2](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/tag/v0.2.2) |

## 检查与发布

[GitHub Actions](https://github.com/ztyawc/codex-proxy-model-fingerprint/actions/workflows/upstream.yml) 每天北京时间 04:19 检查 [lmfpd](https://crates.io/crates/lmfpd) 的稳定版和 [lmfpd-data](https://www.npmjs.com/package/lmfpd-data) 的最新正式版。该任务只跟踪这两个依赖，CPR 版本适配需要单独验证。任一依赖升级时，插件补丁版本号加一。两个依赖一起更新也只发布一个版本。

工作流在 Linux ARM64 和 AMD64 上分别构建、测试，从安装包解出插件再跑会话测试。两边全部通过且主分支没有变化，才会提交版本文件、打标签并发布到 [Releases](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases)。发布包包括两种架构的插件、完整 ZIP 和 SHA-256 校验文件。已部署的网关需要在插件管理中手动升级。

在 Actions 中打开 **Fingerprint updates**，选择 **Run workflow**，分支选 `main`。

- 默认勾选「只构建和验证」，即使没有新版也会构建两个架构。可在运行页的 Artifacts 下载验证包，保留 7 天。
- 取消勾选后执行与定时任务相同的检查。没有新版时跳过构建和发布。构建或测试失败可在修复后重新运行，定时任务也会再次检查。如果提交和标签已推送、发布中断，主分支仍在该提交时可自动续发。

如果长期没有仓库活动，GitHub 可能会[暂停公开仓库的定时任务](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)。届时可在工作流页面选择 **Enable workflow**。

## 构建与源码

按[开发说明](examples/fingerprint/README.md)准备依赖。在目标架构的 Linux 环境中，从仓库根目录运行 `bash scripts/package-fingerprint`。产物写入 `dist/`。也可使用 Zig 交叉编译。

| 目录 | 内容 |
| --- | --- |
| [backend](examples/fingerprint/backend) | Rust 插件、目录查询、访问检查、并发采样与本地评分 |
| [frontend](examples/fingerprint/frontend) | 独立的 Vue 管理页面与 CPR 宿主通信 |
| [deploy](examples/fingerprint/deploy/INSTALL.md) | 首次安装、旧版迁移和停用方法 |
| [scripts/package-fingerprint](scripts/package-fingerprint) | 将前端和后端打包，生成 ZIP 和 SHA-256 校验文件 |

本项目基于 [Codex Proxy 插件示例](https://github.com/zyycn/codex-proxy-plugins) 和 [Codex Proxy RS](https://github.com/zyycn/codex-proxy-rs) 开发，采用 [Apache-2.0](LICENSE) 许可。指纹比对使用 [Dubias](https://github.com/Ikaleio/dubias) 的 Rust SDK，构建时下载并校验 `lmfpd-data`，其[许可文件](examples/fingerprint/LICENSE-lmfpd-data)随源码提供。
