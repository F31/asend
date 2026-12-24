## Why

Console 评估选择本地只读 CLI/JSON 作为首期辅助流程；需要可显式触发的脱敏诊断入口查看计数与投递状态，不暴露正文/私钥，不默认上传。

## What Changes

- 新增 `asend-cli console --data-dir DIR`（仅此参数；缺参/非法退出2）；db 不存在或打开失败 stderr `asend-console failed` 退出1且不创建空库。
- 读取 MessageStore counts 与 sanitized_snapshot，输出 `console messages=N deliveries=N receipt_evidence=N` 及每投递 `delivery message=<hex> state=<Debug> result=<n|none> endpoint=<hex> target_domain=<hex> target_peer=<hex>`；不输出正文。
- 测试：构造一条 Queued outbound 后运行 console 断言计数/元数据且不含正文 secret；空目录无 db 断言退出1与 `db not found`。

## Capabilities
### New Capabilities
- `m1-console-cli`: 本地只读脱敏诊断 CLI 辅助流程。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
