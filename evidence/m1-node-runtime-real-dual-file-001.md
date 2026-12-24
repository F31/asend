# 真实双机文件传输：WSL → Windows 笔记本

- 时间：2026-12-24
- 环境：WSL2 Linux x64 发送（`111111.../121212...`，endpoint `089589...a00`）→ 另一台 Windows 11 x64 笔记本 `192.168.124.18`（`222222.../232323...`，endpoint `c6e8ed...bf5f`），使用局域网 TCP `49210/49213`。
- 传输：`asend-cli send-file` → 笔记本 `asend-cli receive-file`，文件 `/tmp/asend-dual-file.txt` 29 字节。
- 结果：
  - 笔记本输出 `asend-receive-file ready control_addr=0.0.0.0:49210 data_addr=0.0.0.0:49213`；
  - 笔记本保存：`saved transfer_id=030000000035b8cd18f436dcf651ec79 manifest_id=a56fff10b34ca5534113ca184f66fae72cdd956f91088015c9708bd6a1085b60 final_digest=bc55711ac7985b3a3a61354e06a1854d3900a8e7def1ec8d8cc1ec5f71c5b07d route_epoch=1 output_dir=C:\asend\data-b\files\output`；
  - WSL 发送端相同 transfer_id/manifest_id/final_digest，`asend-send-file saved`；
  - 两端摘要一致，文件经真实 TLS 控制通道 + D 数据通道传输。
- 过程问题与修复：此前配对服务端口受到非 TLS 探测导致 `InvalidContentType`，已由 `97fbc22` 修复为忽略无效连接并在超时前重试；配对窗口 120 秒过期后改用显式指纹 `--trust` 直接 `send-file`/`receive-file`（无需完成配对会话）。
- 限制：仅验证了单方向 CLI 文件发送；反向（笔记本→WSL）、Windows 桌面运行时真实双机、断电/弱网/撤权回归仍待做；真实物理双机证据已取得。
