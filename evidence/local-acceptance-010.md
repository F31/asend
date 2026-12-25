# local-acceptance-010

2026-12-25，用户明确授权推送当前本地提交（`HEAD=4d2a61b`）以触发 GitHub Actions 托管 runner 验收。仓库 `https://github.com/F31/asend.git`，推送目标 `main`；本机初始 `origin/main=ced306f`、本地 ahead 38。以下为托管 runner 首次运行、暴露问题修复与最终通过记录。

## 推动历史与 CI 发现

| 顺序 | 推送提交 | GitHub Actions run | 结果 | 发现/修复 |
| --- | --- | --- | --- | --- |
| 1 | `4d2a61b` | `51758805686`（https://github.com/F31/asend/actions/runs/51758805686） | failure（19s，exit 126） | `./scripts/ci-check.sh: Permission denied`：脚本在 git 索引中为 `100644`（本机 core.filemode=false）。修复：`git update-index --chmod=+x scripts/ci-check.sh scripts/baseline.sh`（100755）；workflow 改用 `bash scripts/...` 抗模式回归；新增 `cargo fetch --locked` 步骤，保证后续脚本硬编码 `--offline` 在全新 runner 上可用（`b9b9eea`）。 |
| 2 | `b9b9eea` | `51758950709`（https://github.com/F31/asend/actions/runs/51758950709） | failure（20s，exit 1） | `cargo-fmt is not installed for toolchain 1.96.0`：setup action 未带 rustfmt/clippy。修复：workflow 增加 `rustup component add rustfmt clippy` 并记录版本（`f98a3c1`）。 |
| 3 | `f98a3c1` | `51759057304`（https://github.com/F31/asend/actions/runs/51759057304） | failure（2m33s，exit 101） | 3 个测试目标失败：`asend-protocol` 的 `contract_vectors`、`wire_codec` 与 `asend-core` 的 `m0_4_credit`，均因 `reference/` 被 `.gitignore` 排除，GitHub checkout 不含 `reference/v0.10.1/contracts/test-vectors/{wire,credit}.json`。修复：在仓库内引入参考向量的**逐字节一致副本** `crates/asend-protocol/tests/fixtures/wire.json`、`crates/asend-core/tests/fixtures/credit.json`（SHA-256 与只读 reference 原件一致：wire `bd73127b4edff68df3f6a50b9de1ad3db69284174873f4b3bedd6153e79e268d`，credit `c2b6571577fff1d1618fdcdb6afe19bf4d7a03f92e6f324fd784fc6a45bf0153`），测试改从仓库 fixture 读取，不改写任何参考契约/样例/校验器（`9701d10`）。 |
| 4 | `9701d10` | `51759757696`（https://github.com/F31/asend/actions/runs/51759757696） | **success（job 3m37s）** | 全部步骤通过。 |

## 最终通过运行 51759757696

- 提交：`9701d104799c707c308a2eba1fab6cf39f896d66`；job `architecture-and-baseline`（ID 160011947739），开始 09:03:25Z、完成 09:07:02Z，结论 `success`。
- 环境：`ubuntu-latest`，`rustc 1.96.0 (ac68faa20 2026-05-25)`、`cargo 1.96.0 (30a34c682 2026-05-25)`；步骤依次通过：checkout、setup-rust-toolchain、install rustfmt/clippy、record toolchain、`cargo fetch --locked`、`bash scripts/ci-check.sh`、`bash scripts/baseline.sh`。
- `ci-check.sh` 在 runner 上退出 0：fmt/check/clippy `-D warnings`、architecture 22、六目标独立 feature check、`cargo tree` 禁止依赖、全量 workspace 测试 **80 个 result、307 passed、0 failed**。`openspec CLI not installed; strict validation NOT_RUN in this environment`（脚本按设计记录 NOT_RUN；本地已有 openspec 127 passed 结果，不伪装 runner 执行）。
- `baseline.sh` 在 runner 上退出 0：分页 120 会话/20 条 → 6 页/每页 3 批/共 18 查询、RSS 增量 148 KB；A06 runtime 3 项、HTTP 生命周期 3 项通过；16 MiB 文件 + 20 消息 `file_ms=197 failures=0 p50_us=9 p95_us=16 p99_us=65`。
- 注：`/tmp` 中无 runner 持久性；GitHub Actions 日志保留由 GitHub 管理。首个失败 run 的 Node.js 20 deprecation 提示为 actions/checkout v4 平台提示，不影响结果。

## 本地复核与提交

- 本地 `./scripts/ci-check.sh` 退出 0：80 result/307 passed、architecture 22、openspec 127；`git diff --check` 通过。
- 推送提交：`4d2a61b`（原本地 HEAD）、`b9b9eea`、`f98a3c1`、`9701d10`，远端 `main` 已更新且 run `51759757696` 通过。
- 本次证据与文档更新提交为本地提交；远端通过运行的提交为 `9701d10`。

## 未测项（NOT_RUN）

- 托管 runner 上的 openspec strict validation（runner 无 openspec CLI，脚本输出 NOT_RUN）。
- macOS/Windows 托管矩阵、缓存/并发矩阵、发布签名与产物上传（当前 workflow 仅 ubuntu-latest 单 job）。
- 其他本地已标注的 NOT_RUN：移动真机/Tauri 系统宿主、真实断电/介质损坏、真实双机/跨网卡/弱网、Windows 安装包/服务化/FAT/长时高并发基准。

## 回退方式

- CI 修复回退：还原 `.github/workflows/ci.yml` 的 fetch/components/bash 调用、还原脚本模式为 100644 或移除 workflow 调用、移除 tests/fixtures 副本并恢复测试读取 reference 路径；产品数据格式/schema/协议未变。
- 远端已推送提交需在明确授权范围内 revert/force-push 回退；本轮未改产品代码/schema。

## 下一步

- 托管 runner 验收已通过；若需进一步覆盖，可增加 macOS/Windows runner 矩阵（需评估 runner 资源与时间）或在 GitHub 环境安装 openspec CLI 以在 runner 执行 strict validation。
