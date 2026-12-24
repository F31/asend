## Context
既有 direct 恢复测试覆盖手动恢复；本卡仅验证 scheduled 路径。

## Goals / Non-Goals
**Goals:** scheduled 恢复端到端成功、调度统计/额度归零、文件内容/状态正确。
**Non-Goals:** 同 resume_id 重放（已有网络测试）、并发 RESUME BUSY（已有 FileManager 测试）、双机/断电。
