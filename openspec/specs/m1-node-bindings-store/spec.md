# m1-node-bindings-store Specification

## Purpose
TBD - created by archiving change m1-node-bindings-store. Update Purpose after archive.
## Requirements
### Requirement: 信任绑定持久化
接受模式 node MUST 在启动时加载 data-dir/bindings.json（不存在视为空）、合并 --trust 并回显 trusted=N；损坏文件 MUST stderr bindings failed 退出1且不覆盖；正常 SIGTERM 停机 MUST 保存绑定，重启无需 --trust MUST 继续接受已保存 peer。

#### Scenario: 重启恢复信任
- **WHEN** 以 --trust 启动并接受客户端后 SIGTERM，再不带 --trust 用相同 data-dir/--domain/--peer/--listen 启动，原客户端再次连接
- **THEN** bindings.json 存在，重启 ready trusted=1，第二次握手输出 accepted peer

#### Scenario: 损坏绑定文件
- **WHEN** data-dir 中 bindings.json 内容非法时启动接受模式
- **THEN** 退出1、stderr 含 bindings failed、bindings.json 保持原字节

