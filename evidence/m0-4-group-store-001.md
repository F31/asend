# M0.4bf 群成员持久化、撤权与展示排序

- 日期：2026-12-22
- 范围：SQLite 保存群成员与 epoch、稳定展示排序、撤权过滤与 NotMember 行为
- 工作目录：`/mnt/e/projects/asend`（分支 `main`，基线 `ced306f`，改动未提交）
- 工具链：rustc/cargo 1.96.0；无新增依赖；无外部服务
- 边界：**未实现群 epoch 轮换/远程撤权同步/GUI 展示；正式基准/双机/断电/Windows/NFC/K06/M0 复核仍 NOT_RUN。**

## 变更文件

- `crates/asend-core/src/storage.rs`：新增 group_conversations/group_members 表与 StoredGroup/StoredGroupMember；save_group 事务替换并按 display_order 保存；revoke_group_member 返回是否命中；load_group 按展示顺序加载。
- `crates/asend-core/src/group.rs`：FixedGroup::restore(epoch) 与 sorted_members（domain/peer/endpoint 字节序）；新增 persist_group/revoke_group_member/load_fixed_group（过滤 revoked）。
- `crates/asend-core/tests/m0_2_discovery_group.rs`：新增 `group_members_persist_sorted_and_revoke`（先红灯）。

## 验证结果

| 命令 | 退出码 | 结果 |
|---|---|---|
| `cargo fmt --all -- --check` | 0 | 通过 |
| `cargo check --workspace --locked` | 0 | 通过 |
| `cargo test --workspace --locked` | 0 | 116 通过（新增 1 测试） |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 通过 |
| `openspec validate --all --strict --no-interactive` | 0 | 69 passed, 0 failed |

## 未测项与已知限制

- 群 epoch 仍固定恢复为保存值；未实现撤权触发 epoch 递增/密钥轮换与远程同步。
- 撤权仅本地标记；load_fixed_group 过滤 revoked，若全部成员撤权 restore 会返回 InvalidGroup。
- 展示排序为 domain/peer/endpoint 字节序，不含别名/在线状态等 UI 信息。
- 保存群会删除旧成员并重插，已撤权成员若重新 persist 原 group 会以 revoked=0 恢复；需更高层控制。
- 正式基准/双机/断电/Windows/NFC/K06/M0 复核 NOT_RUN。
- 回退：还原 storage/group 与测试改动，删除新 OpenSpec 变更、本证据并还原 WORK/勾选。
