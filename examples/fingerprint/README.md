# 模型指纹检测

适用于 Codex Proxy RS **3.68.1**。安装和撤回请看 [Docker 部署步骤](deploy/INSTALL.md)。打好的安装包位于仓库根目录的 `dist/`。

在「账号管理 → 操作 → 更多」右边点击「检测指纹」，核对账号，选择模型和计费密钥，再点击「开始检测」。小屏使用指纹图标。一次完整检测会发起三次模型调用，消耗对应 Client Key 及账号的额度。每次打开只读取该账号的模型目录和密钥选项，不发起推理。支持手动刷新模型。

## 并发采样

从 0.2.0 起，默认同时请求三份样本。已挂载同版 CPR 配套管理端时，只需更新插件并切换版本。在 CPR 版本之间升级时需要同时更换配套管理端。可在插件设置中将「采样并发数」(`parallelism`) 改成 2，分两批请求，或改成 1，逐次请求。此设置适用于该插件实例的每轮检测。实际并发还受 Client Key、账号和上游限额约束。

原管理端会在第一批采样期间显示「1/3」，随后快速完成剩余步骤。即使立刻关闭弹窗，已发出的三次请求仍可能计费。

## 工作原理与边界

- 宿主 3.68.1 的插件管理页在独立框架内运行，未开放账号行按钮扩展点。这里使用 [管理端补丁](host/v3.68.1.patch) 和 [新增组件](host/src/views/accounts/components/AccountFingerprintModal.vue)，复用原来的管理认证、账号目录、密钥选项和插件路由。仅在一个已启用的实例提供该检测路由时显示按钮。无需替换网关后端。
- 列表只包含当前账号目录中通过账号模型限制的条目。一个启用的 Client Key 时自动选中，多个时手动选择。访问范围、调度、限额和上游状态仍受网关控制。若启用了自定义模型映射，结果反映请求经网关处理后的实际回复。
- 插件 `ztyawc.model-fingerprint` 只声明管理能力。管理端仍按顺序向 `POST model-fingerprint/v1/sample` 发送三次请求。参数为账号内部 ID、Provider、模型 ID 和 Client Key ID。后两次需附上上一次返回的一次性 `next`。插件按配置提前采样，已有结果的步骤直接复用本轮结果。每批先调用 `host.data.access.check`，再通过 `host.model.execute` 指定账号和 Provider。插件不接收自定义提示词、上游地址或明文密钥。
- 若网关因并发限制只放行一部分请求，插件保留已有样本，后续步骤仅串行补齐明确未发送的探针。全部被拒时提示繁忙。遇到上游限流、调用状态不明或已发送的失败请求时，插件不会自动重发。
- 探针由 [Dubias 的 Rust SDK](https://github.com/Ikaleio/dubias/tree/main/sdk/rust) [`lmfpd`](backend/Cargo.toml) 生成。只提取网关返回的完整文本。三次采样使用不同的目标数字个数。样本在插件进程内存中保存，完成后释放，中途关闭时等待续接的记录约五分钟后释放。最多同时保留 32 轮。插件不记录历史，宿主自身的计费、请求日志和重试策略仍适用。
- 内置 [lmfpd-data](https://www.npmjs.com/package/lmfpd-data)，[版本文件](reference.json)记录数据版本、SHA-256 和构建时间。[构建脚本](reference.py)校验安装包、许可证和清单，并按清单顺序读取分片。运行时将参考库解压到临时目录，通过 SDK 的本地目录入口加载后清理文件。检测不需要访问 lm.ikale.io 或 npm。升级插件即可使用新版数据。
- 结果最多展示三个候选模型。概率只对内置参考库里的候选项有意义，库外模型、网关改写及不完整的回答都会影响结果。样本不足时隐藏概率或提示无法比对。该结果不能证明模型身份，也不表示模型能力。

## 构建

在 Linux 上使用 Rust 1.99.1、Node.js 24、pnpm 12.30.1、Git、Bash、Python 3.11+、curl、GNU tar、sha256sum、zip 和 Rust 原生依赖构建工具（C 编译器、CMake 等）。脚本默认获取 [宿主 v3.68.1](https://github.com/zyycn/codex-proxy-rs/tree/v3.68.1) 的指定提交，使用临时工作区打补丁并构建前端。若 PATH 中没有 `cpr-plugin`，会从同一提交构建打包器。请从本仓库根目录执行。

```bash
# 在目标架构、与部署环境兼容的 Linux 上原生构建
bash scripts/package-fingerprint

# 在新版 Linux 上为官方 Docker 镜像构建，另需 cargo-zigbuild 和 Zig
rustup target add aarch64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint aarch64-unknown-linux-gnu
USE_ZIG=1 bash scripts/package-fingerprint x86_64-unknown-linux-gnu
```

官方 3.68.1 镜像基于 Debian Bookworm，提供 glibc 2.36。原生构建可能要求更高版本，建议在 Bookworm 内编译或用 `USE_ZIG=1` 指定目标 glibc 2.36。可选的 `CPR_SOURCE` 指向包含指定提交的本地宿主 Git 仓库，`PLUGIN_CLI` 指向同版打包器，`LMFPD_DATA_TGZ` 指向已下载的原始数据包绝对路径。

## 验证

```bash
cd examples/fingerprint/backend
cargo fmt --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
```

进程测试通过 SDK 会话模拟宿主，覆盖三档并发、乱序返回、并发受限、拒绝越权、固定账号、续接防重放和完整评分。可通过 `FINGERPRINT_TEST_BIN` 指定从安装包解出的二进制或跨架构运行脚本，再执行 `cargo test --locked --test session`。本地集成验证使用两个有共同模型的模拟上游，核对另一账号收到零次请求，并检查不同 Key 并发上限下的实际请求数。
