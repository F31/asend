## Context
协议 P05/P05.2：等级1临时/LOCAL_WRITE，无成功回执、不自动重发；MessageStore 只有接收端 level1 状态，缺少发送端完成转换。

## Goals / Non-Goals
**Goals:** 新增 complete_local_write；send 等级1不等待 Receipt；输出 result=none/state=local_write；客户端状态 LocalWrite；节点 receipt=false；测试与重启计数更新。
**Non-Goals:** 等级1重发/离线队列/超时失败状态、其他状态机降级规则调整、多收件人/群组/配对流程、双机验收。

## Decisions
1. complete_local_write 只接受 level=1 的已有投递记录；不存在返回 DeliveryNotFound，等级不符 BadFrame。
2. 幂等：已 LocalWrite 保持；若已有更强终态（如 Delivered/Accepted）不降级；否则 Queued/Sending/AckWait/Unknown→LocalWrite，结果清空。
3. 等级1发送成功发送帧即本地完成；不读取服务器可能发来的拒绝回执（尽力语义），连接随后关闭。
