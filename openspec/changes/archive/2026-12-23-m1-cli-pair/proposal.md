## Why

节点信任目前只能由 CLI 参数预置，缺少配对码流程；需要可验证双方 PairCode 后持久化 pending 绑定的最小配对入口。

## What Changes

- 新增 `asend-cli pair` 参数：--data-dir DIR --domain HEX --peer HEX 与二选一 `--listen ADDR`（等待）或 `--addr ADDR`（连接）；缺参/双模式/非法地址退出2。
- 使用 data-dir 身份（不存在则生成）、加载已有 bindings.json（损坏退出1）；配对 TLS 使用 PAIR_ALPN 与既有 pairing_client/server_config（不预设 peer pin，无撤销列表）。
- server 打印 `asend-pair listening addr=IP:PORT`；双方 start 后打印 `asend-pair local_code=<PairCode>`，从 stdin 读取远端 PairCode 并 confirm(1)；要求 outcome Confirmed；register_pending_if_confirmed 后保存 bindings.json，输出 `asend-pair confirmed peer=<64hex> bindings=N`。
- 测试：两个子进程完成监听/连接/交换 codes/双方确认，断言退出0、consecutive confirmed peer 与 bindings=1，双方 bindings.json 中对方 endpoint 为 Pending；缺参 pair 退出2。

## Capabilities
### New Capabilities
- `m1-cli-pair`: CLI 配对码交换与 pending 绑定持久化。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
