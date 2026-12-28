# 模型指纹检测开发说明

从 v0.6.0 起使用 CPR 的管理扩展页，已在官方 3.70.0 上验证。安装、迁移及停用请看[安装说明](deploy/INSTALL.md)。

## 工作原理与边界

- [插件清单](plugin.json)沿用 `ztyawc.model-fingerprint`，仅声明管理能力 v2。后端注册独立页面 `fingerprint`、三个非公开资源和四个 POST 路由。宿主在隔离页面中加载包内的 HTML、CSS 和经典脚本。前端经 `window.codexProxyPlugin.request` 调用本实例的管理路由。
- [目录查询](backend/src/catalog.rs)通过 SDK 的 `dispatch_http` 请求宿主固定路径 `/api/admin/accounts`、`/api/admin/accounts/models`，手动刷新才请求 `/api/admin/accounts/models/refresh`。这些接口的路径和响应字段仍依赖 CPR。账号列表只返回选择和过滤所需的字段。通过 `list_keys` 分页读取启用的密钥，仅返回名称和 ID。
- [检测页面](frontend/src/App.vue)按账号的模型限制过滤目录。只有一个启用的账号或密钥时自动选中对应项。模型、账号或密钥变更会清空旧报告。访问范围、调度、限额和上游状态仍由网关控制。模型映射会影响实际回复。
- 页面按顺序向 `model-fingerprint/v1/sample` 发送三次请求，指定账号内部 ID、Provider、模型 ID 和 Client Key ID。后两次需附上上一步返回的一次性 `next`。每批先调用 `host.data.access.check`，再通过 `host.model.execute` 指定账号和 Provider。插件不接收自定义提示词、上游地址或明文密钥。

## 并发采样

默认在第一步并发请求三份样本，后两步复用已采集的结果。将「采样并发数」(`parallelism`) 设为 2 会分两批请求，设为 1 则逐次请求。实际并发受 Client Key、账号和上游限额约束。停止后续采样时，页面会忽略晚到的结果。已发往网关的请求仍可能完成并计费。

- 若网关因并发限制只放行一部分请求，插件保留已有样本，后续步骤仅串行补齐明确未发送的探针。全部被拒时提示繁忙。遇到上游限流、调用状态不明或已发送的失败请求时，插件不会自动重发。
- 探针由 [Dubias 的 Rust SDK](https://github.com/Ikaleio/dubias/tree/main/sdk/rust) [`lmfpd`](backend/Cargo.toml) 生成。只提取网关返回的完整文本。三次采样使用不同的目标数字个数。样本在插件进程内存中保存，完成后释放，中途关闭时等待续接的记录约五分钟后释放。最多同时保留 32 轮。插件不记录历史，宿主自身的计费、请求日志和重试策略仍适用。
- 内置 [lmfpd-data](https://www.npmjs.com/package/lmfpd-data)，[版本文件](reference.json)记录数据版本、SHA-256 和构建时间。[构建脚本](reference.py)校验安装包、许可证和清单，并按清单顺序读取分片。运行时将参考库解压到临时目录，通过 SDK 的本地目录入口加载后清理文件。检测不需要访问 lm.ikale.io 或 npm。升级插件即可使用新版数据。
- 结果最多展示三个候选模型。概率只对内置参考库里的候选项有意义，库外模型、网关改写及不完整的回答都会影响结果。样本不足时隐藏概率或提示无法比对。该结果不能证明模型身份，也不表示模型能力。

## 构建

在 Linux 上准备 Rust 1.99.1、Node.js 24、pnpm 12.30.1、Git、Bash、Python 3.11+、curl、GNU tar、sha256sum、zip 和原生构建依赖（C 编译器、CMake、pkg-config 和 OpenSSL 开发包）。从仓库根目录运行。

```bash
# 在与目标架构和运行环境兼容的 Linux 上原生构建
bash scripts/package-fingerprint

# 交叉编译或指定目标 glibc 2.36 时，另需 cargo-zigbuild 和 Zig
rustup target add aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint aarch64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint x86_64-unknown-linux-gnu
```

脚本使用锁文件构建独立前端和 Rust 插件，用 `cpr-plugin` 将两者打进一个 .tar.gz，并在 `dist/` 生成校验文件和带说明、许可证的 ZIP。官方 Docker 环境使用 Debian Bookworm，原生构建时应注意 glibc 兼容性。

可用 `PLUGIN_CLI` 指定与 SDK 匹配的打包器。如果 PATH 中没有打包器，脚本使用 [Cargo.toml](backend/Cargo.toml) 锁定的宿主提交编译 CLI，可用 `CPR_SOURCE` 指定包含该提交的本地 Git 仓库。`LMFPD_DATA_TGZ` 可指定原始数据包的绝对路径。

## 验证

```bash
python3 -m unittest discover -s scripts/tests -v
pnpm --dir examples/fingerprint/frontend install --frozen-lockfile
pnpm --dir examples/fingerprint/frontend lint
pnpm --dir examples/fingerprint/frontend build
cd examples/fingerprint/backend
cargo fmt --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

进程测试通过 SDK 会话模拟宿主，覆盖三档并发、乱序返回、并发受限、拒绝越权、固定账号、续接防重放和完整评分。可通过 `FINGERPRINT_TEST_BIN` 指定从安装包解出的二进制或跨架构运行脚本，再执行 `cargo test --locked --test session`。

集成验证可在官方 CPR 上配置两个有共同模型的模拟上游，核对打开页面和刷新模型不会发起推理、采样只到达选中的账号，并检查不同并发上限下的实际请求数。从旧版升级时还应检查原有配置和启用状态。
