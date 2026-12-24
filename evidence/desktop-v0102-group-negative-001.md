# M0.4fh 群发成员校验负向测试（D4.3b1c）

- 日期：2026-12-23
- 范围：`m1-desktop-v0102-loop` D4.3b1c
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 边界：**回环 HTTP 负向校验；不声称真实跨机/平台验收。**

## 变更

`crates/asend-desktop/tests/snapshot.rs` 双桌面群发测试在成功群发前新增负向断言：

| 输入 | 期望 |
|---|---|
| 成员使用本机 sender（domain_a/peer_a） | 400 `INVALID_GROUP` |
| 成员为未绑定身份/端点（99…/98…/97…） | 403 `NOT_TRUSTED` |
| 成员密钥为 16 字节全零 | 400 `INVALID_GROUP` |
| 33 个成员（超过 1..=32 上限） | 400 `INVALID_GROUP` |
| 0 个成员 | 400 `INVALID_GROUP` |
| 重复成员（相同 domain/peer/endpoint 两行） | 400 `INVALID_GROUP` |
| 成员 addr 非 SocketAddr | 400 `INVALID_GROUP` |
| 密钥仅 1 字节/非 32 hex | 400 `INVALID_GROUP` |
| 成员对象含多余字段 | 400 `INVALID_GROUP` |
| 成员对象缺 key | 400 `INVALID_GROUP` |
| 密钥含非 hex 字符（`zz`…） | 400 `INVALID_GROUP` |
| 群发 body 为非对象数组/非 JSON | 400 `INVALID_GROUP` |
| 以上失败后 | `desktop-group.json` 尚不存在，且 B `/api/v1/snapshot` deliveries 计数与负向前一致 |

## 验证

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo test -p asend-desktop --locked` | 0 | 8 passed（约 17.8s） |
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 通过，183 测试 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 126 passed, 0 failed |

## 未测项/限制

- 未覆盖重复端点不同 subject（需额外 Active 绑定，当前会用未绑定 C 返回 NOT_TRUSTED 而非重复端点分支）、缺 local 字段/非法 request body 尺寸等组合；未检查 A 本机 messages.db 是否有 local delivery 行，但 B 投递计数未变且 desktop-group.json 未生成。
- 未测真实跨机/弱网/断电/平台验收（D4.3b2b/D5.4）。

## 回退

还原 `crates/asend-desktop/tests/snapshot.rs`；还原 `m1-desktop-v0102-loop/tasks.md` D4.3b1c 与 `WORK.md`；删除本证据。
