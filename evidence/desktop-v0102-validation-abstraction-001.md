# M0.4eq 桌面 JSON 校验全面助手化

- 日期：2026-12-23
- 范围：`crates/asend-desktop/src/main.rs` JSON 校验与请求体解析（不改变协议/接口/文件格式）
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）

## 变更

- 统一校验助手（文件顶部）：
  - 结构/字段：`has_exact_keys`、`parse_json_body`、`object_body`、`exact_body_keys`；
  - 标量/枚举/十六进制：`string_field`、`str_field_len`、`bool_field`、`u64_field`、`positive_u64_field`、`optional_positive_u64`、`optional_bounded_string`、`enum_field`、`hex_string_len`、`hex_field`；
  - 请求体必填解析：`req_str`、`req_enum`、`req_u64`、`req_hex`、`req_hex_vec`。
- 记录校验迁移：preferences、notices通知/操作、assistant操作与草稿库、members规则/操作/库、send操作、relay settings/记录/操作、inbox库、files操作。
- 请求体解析迁移：preferences PUT、公告发布/确认、member更新、assistant生成/确认/发布/清理、send body、relay send/settings、pairing start/confirm、runtime start/trust/revoke、inbox read、file action、connect preview/invite。
- 去除重复的 `contains_key` 串联、`as_str`/`is_some_and` 链、重复十六进制解码；移除不再使用的 `hex_field_32`；保留原字段闭集/长度/范围/枚举/错误码语义。

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `cargo test -p asend-desktop --locked` | 0 | 8 通过（覆盖主要动作/回环/校验路径） |
| `node crates/asend-desktop/tests/frontend_contract.mjs` | 0 | 此前已通过（仅 Rust 重构未改前端） |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

（本次仅局部重构，未重跑完整工作区 183 测试；desktop 集成套件已全通过。）

## 未做/风险

- 解析/校验错误消息部分改为通用 `field missing or invalid`/`body fields mismatch`，错误码不变；若有外部消费方依赖具体消息文本需同步调整。
- 仍有少量业务级字段检查（如动态数组内容/业务组合约束）保留在具体处理函数中，未过度抽象。
- 未真实浏览器/双机/平台验收；D3.1c/D3.8/D4.3/D4.4/D5.2b2/D5.4 仍 NOT_RUN。

## 回退

还原 `crates/asend-desktop/src/main.rs`；还原 `WORK.md`；删除本证据。
