## Context

P06/P08/P09 定义文件清单摘要、块规则、完成屏障、提交与崩溃对账；现有 M0.1/M0.2 已提供持久消息、绑定与传输基础。本卡先交付本地文件传输核心，以便后续网络接入复用。

## Goals / Non-Goals
**Goals:** 清单与摘要严格校验；块顺序/摘要/去重/冲突；屏障后提交；提交意图+原子 rename+SAVED；中断/改名前后/丢 SAVED 对账；目标不覆盖。
**Non-Goals:** Frame 20～34 编解码与 C/D 通道 TLS 接入、票据一次性/三失败作废、并发 RESUME BUSY、超时器/取消竞争完整矩阵、NFC/K06、M0.4、双机。

## Decisions
1. `FileManager` 以 SQLite 保存 transfer/file 行与状态、代次、检查点、提交阶段；块先写暂存文件并 fsync，再短事务更新 confirmed_end。
2. manifest_id 使用 Entry 原始体长度前缀拼接 BLAKE3；final_digest 按普通文件顺序拼接摘要（空文件参与、目录不参与）。
3. 提交分 INTENT / PUBLISHED / SAVED 三阶段；recover 对 INTENT 校验暂存摘要后完成发布，对 PUBLISHED 检查最终路径存在后置 SAVED，无法证明置 PARTIAL。
4. 目标路径已存在时拒绝覆盖并 FAILED。

## Risks / Trade-offs
- 暂存区使用同一文件系统原子 rename；跨文件系统/Windows 语义未测。
- 未接网络前不代表端到端文件传输完成；证据明确标记残留。
