# CLI 记住已信任设备并复用绑定

- 时间：2026-12-24
- 目标：成功的一次显式指纹文件传输后记住对端设备，后续发送/接收只需 `--trust DOMAIN:PEER`，不再重复输入 64 位端点指纹。
- 实现：
  - `send-file`/`receive-file` 的 `--trust` 支持 `DOMAIN:PEER:ENDPOINT`（显式）或 `DOMAIN:PEER`（从数据目录 `bindings.json` 解析唯一未过期绑定）；
  - 使用显式指纹的文件传输成功完成后，将绑定激活为 `Active` 并持久化到该端 `bindings.json`；
  - 无保存绑定、绑定过期/撤销或同一主体存在多个端点时明确失败并提示使用显式指纹；
  - 保留原显式指纹流程，不改变 TLS/SPKI 校验、文件清单或协议。
- 测试：
  - 回环双进程传输第一次使用显式指纹，成功后两端绑定均为 `Active`；
  - 第二次双方改用 `--trust DOMAIN:PEER` 成功传输 `second.bin`，内容一致；
  - 无绑定使用 `--trust DOMAIN:PEER` 被拒绝并返回 `no saved trusted binding`；
  - 全量 workspace tests、fmt、clippy -D warnings、OpenSpec strict 126/126 通过；Windows CLI release 重建。
- 限制：仍需要首次配对/显式指纹确认；自动发现/二维码扫描未实现；CLI 配对产生的是 Pending 绑定，本优化在首次成功显式文件传输后激活并记住。真实双机复用 `DOMAIN:PEER` 仍需更新笔记本二进制并复验。

## 自动复用唯一绑定

- `--trust` 进一步改为可选：成功传输后若数据目录只有一个未过期绑定，`send-file`/`receive-file` 可省略 `--trust` 自动使用该设备。
- 无绑定返回 `no saved trusted binding, pass --trust ...`；多个绑定返回 `multiple saved trusted bindings, pass --trust ...`，避免误发给错误设备。
- 回环测试第二次传输在双方均省略 `--trust` 的情况下成功，并新增多绑定拒绝测试。
