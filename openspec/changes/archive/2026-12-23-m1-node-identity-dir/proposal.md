## Why

无头节点需要稳定端点身份；重启必须复用同一身份，首次启动生成并持久化，缺失一半文件时必须失败而不是静默重建。

## What Changes

- identity 增 `load_or_generate_in_dir(dir)`：cert.der 与 key.pk8 均存在则加载；均不存在则生成并保存后重新加载；只有一个存在返回 Certificate 错误。
- `asend-cli node` 支持 `--data-dir DIR`（非空）；启动前加载/生成身份，失败 stderr `asend-node identity failed` 退出 1；ready 行追加 `endpoint=<64位hex>`；密钥文件权限沿用 0600。
- 测试：两次启动同一目录 endpoint 相同且 cert/key 存在、key 权限0600；半目录失败退出1。

## Capabilities
### New Capabilities
- `m1-node-identity-dir`: node 身份目录加载/生成。

## Impact
- 修改 `identity.rs`、`asend-cli/src/main.rs`、`asend-cli/tests/node.rs`；更新 WORK/OpenSpec。
