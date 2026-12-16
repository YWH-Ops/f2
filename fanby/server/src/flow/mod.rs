//! 组合层：把多条原子命令编排成一段有始有终的作战流程。
//!
//! 这一层的共同特征是「有状态机、跨 tick、要定期结算」：高层作战任务
//! （发起 → 集结 → 开打 → 结算 → 结束）、要塞建造与升级、部队战力评估。
//! 它与玩法层的区别是：玩法层回答「这条命令怎么生效」，组合层回答
//! 「这几步按什么顺序、什么时候发生」。

pub mod army_eval;
pub mod conquer;
pub mod fort;
pub mod guild_operation;
pub mod guild_operation_ai;
pub mod guild_ops;
pub mod land_info;
pub mod mail;
pub mod misc;
pub mod tax;
