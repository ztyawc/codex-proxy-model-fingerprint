# Codex Proxy RS 3.68.1 模型指纹检测

适用于官方 Linux Docker Compose 部署，站点根路径为 `/`，网关服务名为 `codex-proxy-rs`。从 [Releases](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases) 下载服务器架构对应的完整 ZIP 并解压。ARM64 用 `linux-arm64.zip`，AMD64 用 `linux-amd64.zip`。

## 从旧版 CPR 升级

**网关已升到 3.68.1 时，需要同时更新配套管理端和插件。** 旧版插件可能因版本限制被停用。不要强制启动旧版，也不要加载旧的 `compose.fingerprint.yaml` 或 `compose.fingerprint-3.67.0.yaml`，这两份配置都固定了旧版网关镜像。

1. 按下方「挂载管理端」在服务器上切换页面。保留旧版页面目录和挂载配置。新版脚本会使用单独的 3.68.1 目录和配置文件。
2. 强制刷新浏览器，进入「插件 → 插件管理 → 模型指纹检测 → 手动安装版本」。上传 ZIP 里的 `ztyawc.model-fingerprint-<版本号>-aarch64-unknown-linux-gnu.tar.gz`，AMD64 选择带 `x86_64` 的文件。不要解压这个插件包。
3. 核对同名 `.sha256` 后确认安装并切换版本。若「当前版本」仍是旧版，打开「版本」切换到新版本。**若配置仍是停用状态，点「启用」。** 切换时保留原有并发设置，无需卸载旧插件。已挂载 3.68.1 配套管理端后，后续同一 CPR 版本的插件更新只做第 2、3 步。

## 首次安装

先按下方步骤挂载管理端，再进入「插件 → 插件管理 → 安装插件 → 上传包」。选择对应架构的插件包，核对摘要后确认安装并启用。插件以 `trustedProcess` 模式运行，与网关具有相同系统权限。请确认来源。无需在插件中填写上游密钥。

## 挂载管理端

将以下三个文件上传至 VPS 的 CPR 部署目录，即包含 `compose.yaml` 和 `config.yaml` 的目录。示例使用 `/opt/codex-proxy-rs/deploy/`。

- `install-web.sh`
- `fingerprint-web-3.68.1.tar.gz`
- `fingerprint-web-3.68.1.tar.gz.sha256`

请先保存部署配置，确认当前运行的 CPR 是 3.68.1。脚本会检查版本、校验压缩包，并在本地缺少指定镜像时拉取官方 3.68.1 镜像。它会用现有 `compose.yaml` 和新版挂载配置重建网关容器，可能短暂中断请求。数据库和 Redis 容器保持运行。若有其他自定义 Compose 叠加文件，请将这些文件一并加入脚本的 Compose 参数，保留自定义配置。

```bash
cd /opt/codex-proxy-rs/deploy
bash install-web.sh
```

脚本从 `./fingerprint-web-3.68.1` 只读挂载到 `/app/web/dist`。重试时可复用内容完全一致的文件，遇到同名不同内容会停止。以后用 Compose 重建当前版本时，保留这两个参数以继续显示检测按钮。

```bash
docker compose -f compose.yaml -f compose.fingerprint-3.68.1.yaml up -d --no-deps --no-build --wait codex-proxy-rs
```

## 验证

强制刷新页面，进入「账号管理」。正常情况下「更多」右侧出现「检测指纹」，窄屏显示指纹图标。没有按钮时，检查当前版本和启用状态、只读挂载以及前置代理的静态缓存。

打开弹窗、选择该账号的模型和计费密钥不会发起推理。点击「开始检测」后，默认并发发送三次模型请求，消耗对应密钥和账号额度。已发出的请求在关闭弹窗后仍可能计费。限流时可在插件设置中将「采样并发数」改为 2 或 1。

指纹库随插件提供，在本机比对。插件通过网关发出指定账号的探针，不向 lm.ikale.io 发送账号、密钥或回复。结果只能表示在参考库中的相对匹配程度。

## 恢复原版管理端

停用指纹插件并强制刷新即可隐藏按钮。若需要撤回静态挂载，仍处于 3.68.1 时在同一目录执行以下命令。此操作会短暂重建网关，恢复同版本官方管理端，网关仍为 3.68.1。

```bash
bash install-web.sh --rollback
```

若网关已经无法启动且本地仍有官方 3.68.1 镜像，可直接执行以下命令撤回挂载。

```bash
CPR_IMAGE=ghcr.io/zyycn/codex-proxy-rs:3.68.1 docker compose -f compose.yaml up -d \
  --no-deps --no-build --pull never --wait --wait-timeout 180 codex-proxy-rs
```

再次升级 CPR 前请先停用指纹插件并撤回挂载。其他版本需要对应的管理端和插件包。
