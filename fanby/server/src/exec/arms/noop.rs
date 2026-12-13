//! 故意空转的命令白名单。
//!
//! 这些命令的**面板数据全部来自客户端本地 DB 或 pb 段**，服务端没有任何可改的
//! 状态；只要回一个合法、非空的 json，客户端就能关掉确认框、走下一步。把它们
//! 集中在一处，是为了回答「这个 cmd 为什么什么都不做」——以后要给某个面板做
//! 真实结算，改这一份文件即可，不必再去 `dispatch.rs` 的巨型 `match` 里翻。
//!
//! 回包形状两条铁律：
//!   - `OK = {"result":1}`：确认类弹窗（征兵/科技/扩建/拆迁…）只认 result=1，
//!     回 0 会让按钮一直转圈；
//!   - `EMPTY_OBJ = {}`：读类命令（公会 `UNION_*` 的 100/103/104/111/112、
//!     135 的城池列表）必须**非空**——C++ `GCJsonCmdHandler` 收到空 json 会
//!     `console.log(error)+return`，不清 `m_bNeedResendCmd`，客户端反复重发并弹
//!     「网络不给力」。数据在这些命令的 pb 段（`reply_pb` 生成）。

/// 只关确认框的写类命令。
pub(crate) const OK: &str = "{\"result\":1}";

/// 读类命令的占位对象：pb 段才是数据，json 只要非空。
pub(crate) const EMPTY_OBJ: &str = "{}";

/// `552 RESEARCH_TECH_USER`（科技升级）、`85`、`87 HERO_EXCHANGE`、
/// `610 HERO_TYPE_TRANSFORM_EXP`（技能经验转换）——**文档用途**：这份表的
/// 权威副本是 `dispatch.rs` 的 match 臂，这里是给人看的索引，编译期不参与判定。
#[allow(dead_code)]
pub(crate) const RESULT_ONLY: &[u32] = &[552, 85, 87, 610];

/// 公会写/读族里 json 段不承载数据的命令：`100/103/104/111/112/121/136/148`。
/// **文档用途**，同上。
#[allow(dead_code)]
pub(crate) const UNION_EMPTY: &[u32] = &[100, 103, 104, 111, 112, 121, 136, 148];
