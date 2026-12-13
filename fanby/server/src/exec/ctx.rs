//! 一条 `CG_JSON_CMD` 执行期间跨命令臂共享的状态。
//!
//! 这些字段原来是 `dispatch()` 里的局部变量。上百条臂会读写它们，所以
//! 「把臂按行搬进子模块」走不通——子模块借不到父函数里的可变局部量。
//! 收进结构体后，臂可以连同 `&mut CmdCtx` 一起搬走，行为不变。
//!
//! 命名保持短：`cx.conquer` / `cx.refresh_attr`。

/// `CG_JSON_CMD` 一条命令执行期间跨分支共享的状态。
#[derive(Default)]
pub(crate) struct CmdCtx {
    /// cmd 6 达成占领：(wid, 本次出征的 armyId)。
    pub(crate) conquer: Option<(i32, i32)>,
    /// cmd 6 目标是特殊地形（水面/山体）或城池格：客户端标题就是「特殊地形，
    /// 不可占领」，服务端必须拒绝，且不能走正常占领推送分支。
    pub(crate) conquer_denied: bool,
    /// 本次命令刚达成「建立势力」（九宫格占满）：reply 后要推 2008 +
    /// Tb_world_city(union_id) + 日志行，客户端才会把主城从「在野」
    /// 刷成势力样式并弹「创建势力成功」。
    pub(crate) nation_new: bool,
    /// 放弃倒计时：Some(wid) = cmd 56 开始 / cmd 308 取消，reply 后要
    /// 重推 2008 + Tb_world_city 行（state/end_time 变了）。
    pub(crate) drop_started: Option<i32>,
    /// reply 后是否再推一次 cmd 90005 attr 刷新（cmd 6 走两阶段分支
    /// 自行处理，不使用这个）。刷新里的行军覆盖由 user.marches 自动
    /// 生成，这里只需要一个布尔标志。
    pub(crate) refresh_attr: bool,
    /// 本次命令是否改动过地面事件表（扫荡领取 / 卡包等），需要补推
    /// Tb_user_field_event 行，否则客户端事件图标不消失。
    pub(crate) event_changed: bool,
}
