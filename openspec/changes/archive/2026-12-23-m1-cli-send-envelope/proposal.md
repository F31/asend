## Why

节点已能接收 Envelope 并回执，但缺少发送端 CLI，无法仅用项目命令完成端到端消息投递验证。

## What Changes

- 新增 `asend-cli send` 子命令参数：--data-dir DIR --addr ADDR --domain HEX --peer HEX --trust DOMAIN:PEER:ENDPOINT --to-domain HEX --to-peer HEX --text TEXT；缺失/重复trust/非法参数 stderr usage 退出2。
- 发送端加载/生成身份，注册服务端 pending 绑定，connect_business（基础能力），构造 delivery=3 text/plain Envelope（message/conversation 16字节非零本地ID、target=Subject.target_bytes、TTL 60s），发送并等待同 message_id 的 Receipt；成功打印 `sent message=<hex> result=<n> endpoint=<hex>`（不打印正文），失败退出1。
- 端到端测试：节点运行中执行 send 子进程，断言退出0/输出 result=2 endpoint=server pin，节点输出 accepted 与 envelope duplicate=false count=2 receipt=true；重启去重断言更新 count=2；新增缺参 send 退出2测试。

## Capabilities
### New Capabilities
- `m1-cli-send-envelope`: CLI 发送文本 Envelope 并等回执。

## Impact
- 修改 `asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
