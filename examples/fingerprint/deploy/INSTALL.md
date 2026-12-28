# 安装模型指纹检测

从 v0.6.0 起，检测页面随插件安装。已验证官方 CPR 3.70.0。宿主须为 3.70.0 起的 3.x 并支持插件协议 9 和管理能力 v2。若仍在 CPR 3.69.0，请继续使用配套的 v0.5.1。

## 选择安装包

从 [Releases](https://github.com/ztyawc/codex-proxy-model-fingerprint/releases/latest) 下载与 **网关服务器** 匹配的文件。使用 ZIP 时，只解压外层 ZIP。上传时选择里面的 .tar.gz。

| Linux 网关架构 | 要上传的文件 |
| --- | --- |
| ARM64，例如甲骨文 Ampere A1 | `ztyawc.model-fingerprint-<版本号>-aarch64-unknown-linux-gnu.tar.gz` |
| AMD64，例如 Intel 或 AMD 服务器 | `ztyawc.model-fingerprint-<版本号>-x86_64-unknown-linux-gnu.tar.gz` |

插件以 `trustedProcess` 模式运行，与网关具有相同系统权限。请确认来源。上传前可在下载设备上计算 .tar.gz 的 SHA-256，与同名 .sha256 文件核对。已使用 CPR 官方管理端的用户全程可在浏览器操作。若仍在加载旧版指纹插件提供的管理端，请先看下方的「旧版管理端挂载」。

## 已有插件

1. 在「插件 → 插件管理」中打开「模型指纹检测」的管理菜单，选择「手动安装版本 → 上传包」。即使原版本因不兼容已停用，也无需卸载。
2. 选择 .tar.gz，点「下一步」。核对版本、发布者和适用平台，点「安装新版本 → 确认切换」。
3. 检查当前版本和启用状态。如果仍停用，点「启用」。原有实例的「采样并发数」会保留。

## 首次安装

打开「插件 → 插件管理 → 安装插件 → 上传包」，选择 .tar.gz，核对预览信息后确认安装并启用。使用网关里已有的账号和 Client Key，无需向插件填写明文密钥。

## 使用和停用

从侧栏「插件 → 模型指纹检测」进入，也可以到「插件管理 → 扩展页」，找到模型指纹检测，点「打开页面」。账号行上不再提供检测按钮。如找不到页面，请检查当前插件是否运行、版本是否兼容，再强制刷新浏览器。

按名称或邮箱搜索账号，从该账号的模型列表中选择测试模型，再选计费密钥。模型缺失时可点「测试模型」右侧的刷新按钮。若账号或密钥刚有变更，请点「刷新列表」。

打开页面和选择模型不会发起推理。点「开始检测」后，完整的一轮会向指定账号发送三次模型请求并消耗所选密钥的额度。默认并发 3，限流时可改为 2 或 1。「停止后续采样」只能阻止页面继续请求下一步，已发出的请求仍可能计费。结果仅供参考。

在插件管理里停用即可关闭扩展页。需要回退时，只能切换到与当前宿主兼容的版本。旧版 v0.5.1 无法在 CPR 3.70.0 运行。

## 旧版管理端挂载

**只有还在用旧版指纹管理端挂载的用户需要处理一次。** 以后升级 CPR 时，从部署命令或脚本中移除旧的 `-f compose.fingerprint-*.yaml` 参数，保留自己的其他配置。旧配置会固定旧版镜像，请勿在新网关上运行旧版 install-web.sh 或它的回滚命令。

若不确定是否仍有挂载，在使用官方 Compose 的服务器上检查。目录按实际安装位置调整。

```bash
cd /opt/codex-proxy-rs/deploy
docker inspect --format '{{.Config.Image}}{{range .Mounts}}{{println}}{{.Source}} -> {{.Destination}}{{end}}' \
  "$(docker compose -f compose.yaml ps -q codex-proxy-rs)"
```

若没有 `fingerprint-web-...` 指向 `/app/web/dist`，可直接回到浏览器安装。若存在这个挂载，请先备份部署配置，去掉指纹挂载后用**当前相同版本的官方镜像**重建网关服务一次。此操作可能短暂中断请求。保留数据库、Redis 和数据目录。

以下示例仅适用于**已运行官方 3.70.0、使用标准 compose.yaml 且没有其他自定义叠加配置**的部署。其他版本不要照抄镜像标签。若使用了其他 Compose 文件，按原部署方式保留它们。

```bash
cd /opt/codex-proxy-rs/deploy
CPR_IMAGE=ghcr.io/zyycn/codex-proxy-rs:3.70.0 docker compose -f compose.yaml up -d \
  --no-deps --no-build --wait --wait-timeout 180 codex-proxy-rs
```

再次检查挂载，确认旧页面已移除。强制刷新浏览器，按「已有插件」切换版本。以后单独更新指纹插件只需上传插件包。
