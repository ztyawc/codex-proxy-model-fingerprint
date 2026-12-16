# Codex Proxy RS 3.65.0 模型指纹检测

## 从 0.1.0 升级

已有「检测指纹」按钮时，只更新插件即可。无需卸载旧版、替换管理端或重建 Docker 容器。

1. 等正在进行的检测结束。进入「插件 → 插件管理」，打开「模型指纹检测」的管理窗口，点击「手动安装版本」。
2. 在「更新插件 → 上传包」中选择与服务器架构对应的 `ztyawc.model-fingerprint-0.2.0-*.tar.gz`，不要解压。点击「下一步」，核对 SHA-256 后安装并确认切换。
3. 检查「当前版本」为 **0.2.0** 且已启用。如果仍为 0.1.0，打开「版本」，点击「切换至 0.2.0」。刷新账号管理页即可检测。

默认每轮同时发起 3 次采样，仍只检测选中的账号和模型。若出现频繁限流，打开「模型指纹检测 → 设置」，把「采样并发数」改为 2 并保存，设为 1 即恢复串行。实际速度受 Client Key、账号和上游并发限制影响。原页面可能在「正在采样 1 / 3」停留一会儿，随后直接显示结果。

## 首次安装

这是给 Docker Compose 部署的安装包。先在电脑上解压外层 ZIP。里面有两个用途不同的压缩包。

| 文件 | 用途 |
| --- | --- |
| `ztyawc.model-fingerprint-0.2.0-aarch64-unknown-linux-gnu.tar.gz` | Linux ARM64 插件，在管理端上传。x86_64 版本的文件名含 `x86_64` |
| `fingerprint-web-3.65.0.tar.gz` | 管理端静态文件和 Compose 挂载配置，单独传到 VPS |
| `*.sha256` | 对应文件的 SHA-256 校验值 |

仅适用于 3.65.0、站点根路径 `/` 和原版管理端。插件自身不具备修改账号行的扩展点，所以两部分都要装。部署时网关容器会短暂重建，正在进行的请求可能中断。建议在空闲时操作。数据库和 Redis 容器保持运行。

### 1. 在管理端安装插件

进入「插件 → 插件管理 → 安装插件 → 上传包」。选择服务器架构对应的 `ztyawc.model-fingerprint-*.tar.gz`，保留压缩格式。核对安装界面的 SHA-256 和同名 `.sha256` 文件。插件按宿主的 `trustedProcess` 模式运行，与网关使用同一系统身份。确认信任后安装，检查「模型指纹检测」实例已启用。无需填写上游密钥或配置调度规则。

### 2. 挂载管理端

用 SFTP 或 SCP 将 `fingerprint-web-3.65.0.tar.gz` 及同名 `.sha256` 上传到 VPS 的 `/opt/codex-proxy-rs/deploy/`。以下命令适用于该目录下已有 `compose.yaml`、应用服务名为 `codex-proxy-rs` 的部署。

先检查当前镜像、版本及文件名。脚本只接受正在运行的官方 3.65.0 镜像，避免覆盖同名挂载目录。如果检查失败，请先核对当前目录和版本。

```bash
(
  set -eu
  cd /opt/codex-proxy-rs/deploy
  cid=$(docker compose -f compose.yaml ps -q codex-proxy-rs)
  test -n "$cid"
  image=ghcr.io/zyycn/codex-proxy-rs:3.65.0
  test "$(docker inspect -f '{{.Config.Image}}' "$cid")" = "$image"
  test "$(docker inspect -f '{{.Image}}' "$cid")" = "$(docker image inspect -f '{{.Id}}' "$image")"
  test ! -e fingerprint-web
  test ! -e compose.fingerprint.yaml
  sha256sum -c fingerprint-web-3.65.0.tar.gz.sha256
  tar -xzf fingerprint-web-3.65.0.tar.gz
  test -s fingerprint-web/index.html
  docker compose -f compose.yaml -f compose.fingerprint.yaml config -q
  docker compose -f compose.yaml -f compose.fingerprint.yaml up -d \
    --no-deps --no-build --pull never --wait --wait-timeout 180 codex-proxy-rs
)
```

该操作只给应用增加 `./fingerprint-web:/app/web/dist:ro` 挂载，固定已有镜像版本。原始 `compose.yaml`、`config.yaml` 与数据目录保留。以后重建这套 3.65.0 应用时也要带上两个 `-f` 参数，否则会恢复原版页面。直接重启现有容器会保留挂载。

### 3. 确认与使用

强制刷新网页，在「账号管理」的「更多」右边找到「检测指纹」。窄屏只显示指纹图标。若未出现，请检查是否只有一个已启用的指纹插件实例、挂载是否生效，以及浏览器或前置代理是否缓存了旧页面。

1. 打开目标账号，选择该账号模型目录中的一个模型。可点击刷新按钮重新获取目录。没有可用模型时请检查目录和账号模型限制。
2. 选择一个能使用该账号和模型的 Client Key。只有一个启用的 Key 时会自动选中。检测调用会占用额度，进入弹窗不会触发推理。
3. 点击「开始检测」。默认同时发送三次请求。关闭弹窗会停止后续采样，已发出的调用仍可能计费。再次检测会新开一轮。
4. 三份有效回复可给出参考库内候选项及相对概率。部分样本有效时只给排序，无有效样本时不显示匹配。结果无法证明模型身份，也不衡量智力。

指纹库随插件提供，在 VPS 内比对。插件只向网关请求指定账号执行探针，不向 lm.ikale.io 发送账号、密钥或回复。宿主照常执行权限、路由、计费和日志策略。

## 撤回与升级

在插件管理中停用「模型指纹检测」并刷新网页，按钮即可隐藏。若要完全恢复原版管理端，在 **仍使用 3.65.0** 时运行以下命令。此操作也会短暂重建网关。

```bash
cd /opt/codex-proxy-rs/deploy &&
CPR_IMAGE=ghcr.io/zyycn/codex-proxy-rs:3.65.0 docker compose -f compose.yaml up -d \
  --no-deps --no-build --pull never --wait --wait-timeout 180 codex-proxy-rs
```

若挂载后网关不健康，可直接执行上述恢复命令，再停用插件。用浏览器强制刷新并检查容器健康状态。升级 Codex Proxy RS 前先停用插件、撤回静态挂载。请勿将本包挂到其他版本。
