//! 会话层：一条游戏 TCP 连接的会话对象。
//!
//! 只保存「这条连接是谁、走到哪一步、要往哪张在线表登记」这一层信息，
//! 不含任何协议解析与玩法状态（那些在 exec / game 层）。连接结束时靠
//! `Drop` 做配对回收，避免各条 return 路径漏减在线数。

use std::sync::Arc;

use crate::logic::Shared;

/// 一条游戏 TCP 连接的会话守卫：只有收到过数据（首个字节）才计入
/// conn_active/conn_total；连接结束时配对递减。空连接（后台健康探测）不计数。
pub struct Session {
    shared: Arc<Shared>,
    pub(crate) opened: bool,
    /// 该连接是否已走过 CGConnect（即「游戏内」长连接）。登录探测连接
    /// 只发 CLAskLogin 就关闭，不能往它推 90005，否则客户端登录流程会
    /// 收到计划外数据包而中断（表现为卡在标题页不发 CGConnect）。
    pub(crate) game: bool,
    /// 该连接当前登录的账号（换号时更新旧账号的在线登记）。
    account: Option<String>,
    region: i32,
}

impl Session {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            opened: false,
            game: false,
            account: None,
            region: 0,
        }
    }

    pub fn mark_open(&mut self) {
        if !self.opened {
            self.opened = true;
            self.shared.note_conn_open();
        }
    }

    pub fn mark_online(&mut self, account: &str, region: i32) {
        if self.account.as_deref() == Some(account) {
            return;
        }
        if let Some(old) = self.account.take() {
            self.shared.note_offline(&old);
        }
        self.account = Some(account.to_string());
        self.region = region;
        self.shared.note_online(account, region);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.opened {
            self.shared.note_conn_close();
        }
        if let Some(a) = self.account.as_ref() {
            self.shared.note_offline(a);
        }
    }
}
