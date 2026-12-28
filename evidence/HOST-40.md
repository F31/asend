# HOST-40 跨机托管独立 wire 契约草案与 Phase 1 纯 codec

2026-12-27，任务 **HOST-40**（按 HOST-38 阶段拆分：新增独立 wire 契约附录与纯字节 codec，仅纯编解码范围评审通过；无网络/无监听/无 ALPN 绑定/无 schema/无 UI/无新依赖，不改 r2/X101）。基线 `3140687`（工作区含 HOST-19～HOST-39 未提交改动）；未提交、未推送。

## 1. 目标与边界

- 定义独立于 r2 的托管逻辑请求/响应规范帧格式（长度前缀 + canonical 严格递增 TLV 字段）并实现纯 codec；
- 不新增网络入口/TLS/ALPN 绑定/会话/背压/并发/限流；不持久化 replay 状态；不修改 `asend-protocol` r2 帧/ALPN/`Envelope`/X101；不新增外部依赖/serde/文件/数据库/UI；
- 整体契约仍 `PROPOSED_NOT_FROZEN`，远程控制仍 `DRAFT_NOT_FROZEN`/`NOT_FROZEN`；HOST-41+ 与真实跨机 HOSTING ND 仍 `BLOCKED/NOT_RUN`。

## 2. 红灯（test-first）

- 新增 `crates/asend-kernel/tests/hosting_wire_codec.rs`（3 项）与 architecture 守卫：实现前因 codec 类型/函数缺失编译失败退出 **101**（`evidence/HOST-40/red-wire-codec.log`）；wire 契约文件缺失时纯度守卫失败退出 **101**（`evidence/HOST-40/red-wire-guard.log`）。

## 3. 实现与契约

- 新增 `openspec/changes/m1-hosting-grant/cross-machine-wire-contract.md`：状态 `PROPOSED_NOT_FROZEN`；评审范围 `APPROVED_FOR_PURE_CODEC_ONLY`（仓库内边界评审）；定义帧前缀/最大 16384 字节 body/canonical 严格递增字段/重复·乱序·未知字段·缺失字段·错误 wire type·非法 bool/枚举/UTF-8/超长字段拒绝、请求 1..23 字段表、响应 1..8 字段表、错误表与固定向量说明；明确传输/mTLS/ALPN `asend-hosting/1`/replay 持久化/真实跨机全部 `NOT_RUN`，r2/X101 不变；
- 新增 `crates/asend-kernel/src/hosting_wire.rs` 并从 kernel 导出：
  - 帧编解码 `encode_hosting_remote_request`/`decode_hosting_remote_request`/`encode_hosting_remote_response`/`decode_hosting_remote_response`；
  - 长度前缀解析拒绝 `MissingLengthPrefix`/`ZeroLength`/`FrameTooLarge`/`Truncated`/`TrailingBytes`；版本非 1 拒绝 `UnsupportedVersion`；
  - 字段读取严格递增/范围 1..max、类型匹配、必需字段完整、字符串上限 1024 且 UTF-8 校验、bool 仅 0/1、渠道/动作/结果码枚举值校验；未知/重复乱序/错误字段全部显式错误；
  - `HostingRemoteResponse.result_code`/`state` 改为拥有型 `String`/`Option<String>` 以支持解码（同步 HOST-39 逻辑测试与验证，纯逻辑语义不变）；
  - 不引入 serde/网络/TLS/SQLite/文件系统/协议 crate 依赖；
- `crates/asend-core/tests/architecture.rs` 新增 `hosting_wire_codec_stays_pure_and_unwired`：禁止 codec 出现 net/Tcp/tokio/rustls/rusqlite/std::fs/serde/asend_protocol/`asend-hosting/1`；断言 r2 `asend-protocol` 源码不含 `hosting_wire`/`HostingWire`。

## 4. 测试与固定向量

- `hosting_wire_codec` **3 passed**（`evidence/HOST-40/green-wire-codec.log`）：
  - 请求/响应 roundtrip、最小请求（缺省可选字段）roundtrip；
  - 截断/尾随/缺前缀/零长度/超限/未知字段/重复乱序/缺失字段/错误 wire type/非法版本/非法 bool/非法 action/非法 UTF-8/超长字符串/非法 result 拒绝；
  - 独立字段布局生成 golden hex 向量的最小请求与 unknown 响应编解码一致（`golden_vectors_match_independent_field_layout`）。
- HOST-39 `hosting_remote_contract` 4 passed 回归（`green-wire-codec.log`）。
- `architecture` **33 passed**（新增 wire 纯度守卫；`evidence/HOST-40/architecture.log`）。

## 5. 验证结果

- `cargo fmt --all -- --check`：退出 0（`fmt.log`）。
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings`：退出 0（`clippy.log`）。
- `openspec validate --all --strict`：127 passed（`openspec.log`）。
- `git diff --check`：退出 0（`diff-check.log`）。
- 全量 `./scripts/ci-check.sh`：退出 **0**；114 个 test result 全部 ok，**409 passed / 0 failed**；openspec `Totals: 127 passed, 0 failed`（`evidence/HOST-40/ci-check.log`、`ci-check.exit`）。

## 6. 边界与 NOT_RUN

- 仅纯 codec 与契约草案；未实现 mTLS/证书轮换/端点固定、ALPN `asend-hosting/1` 监听/配置/会话/背压/并发/限流、持久 replay 与 `hosting.sqlite` schema 迁移（HOST-41）、远程只读平台运营（HOST-42）、会员取件 ND45（HOST-43）、协传 ND46/47 与限速 ND42（HOST-44）、外部存储 ND39（HOST-45）、平台远程写/接管独立审批（HOST-46）；
- 真实跨机 HOSTING ND06～ND47、附件25、独立实现/安全评审/断电/弱网/容量/Windows/macOS 跨机证据仍 `BLOCKED/NOT_RUN`；`tasks.md` 2.2/2.3/2.4/3.1 保持未勾选；远程控制状态仍 `NOT_FROZEN`；
- 本次 wire 评审为仓库内纯 codec 范围评审，非外部安全审计；传输上线前仍需独立评审。

## 7. 回退方式

- 删除 `openspec/changes/m1-hosting-grant/cross-machine-wire-contract.md`、`crates/asend-kernel/src/hosting_wire.rs`、`crates/asend-kernel/tests/hosting_wire_codec.rs`、`evidence/HOST-40.md`、`evidence/HOST-40/` 与 `WORK.md`/implementation-plan 记录；
- 还原 `crates/asend-kernel/src/lib.rs` 的 `mod hosting_wire;`/`pub use hosting_wire::*;`、`HostingRemoteResponse` 拥有型字段改动与 HOST-39 测试同步，以及 `crates/asend-core/tests/architecture.rs` 新增守卫（恢复 architecture 32 项）；
- 不改 r2 协议/数据库/schema/历史证据或 `evidence/UI-GUIDE-01/`。
