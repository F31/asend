# Console 本地只读权限与离线/恢复负向测试

- 时间：2026-12-24
- 范围：`m1-console-telemetry` 2.3b 的本地只读诊断部分（远端遥测/权限/撤权/策略与账号模型单列 2.3b-permission NOT_RUN）
- 变更：
  - 核心新增 `MessageStore::open_read_only(path)`：`SQLITE_OPEN_READ_ONLY` + `PRAGMA busy_timeout=0; PRAGMA query_only=ON;`，不执行 schema 创建/迁移，缺失文件直接报错且不建库。
  - CLI `console --data-dir DIR` 改用 `open_read_only`，保持只输出脱敏 counts/delivery 元数据、不输出正文。
- 新增测试：
  - `read_only_store`：只读打开缺失库报错且不创建文件；只读打开有效库可 counts/sanitized_snapshot；只读句柄调用 `prepare_outbound` 写入被拒绝；数据库文件字节前后不变。
  - CLI console：有效库读取、重复执行稳定、DB 字节不变、无正文泄露；损坏库 `asend-console failed` 退出 1 且原字节不变；缺失库退出 1 不建库；非法参数退出 2。
- 验证：全量 192 测试通过；fmt/check/clippy、OpenSpec strict 126/126。
- 限制：仍无远端遥测/账号/策略/权限撤销模型与导出保留清理；SQLite WAL 模式下 `.db-wal/.db-shm` 可能出现但主库字节不被修改；真实宿主/UI/桌面/移动证据与 2.4/3.1 NOT_RUN。
