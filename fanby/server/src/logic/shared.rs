//! 全局运行态：在线表、广播节流、野战场部队，以及新增角色的默认都城坐标。
//!
//! 这一层只被 `logic` 与网关读：网关每来一个连接就 `Arc<Shared>` 一份，
//! AI 线程、定时 tick 也共享同一份。不含任何协议解析、不发包。
//!
//! 从 `logic/mod.rs` 整块搬出（S18），路径 `crate::logic::Shared` 等由
//! `mod.rs` 的 `pub(crate) use shared::*;` 保持可用。

use super::*;

/// 进程级运行计数（后台页读它区分「在听」和「真在服务」）。
#[derive(Default)]
pub struct RuntimeStats {
    /// 当前活跃的游戏 TCP 连接数（收到过任一字节的连接才计入）
    pub conn_active: AtomicU64,
    /// 累计游戏连接数（同样只计真正开始收数据的连接）
    pub conn_total: AtomicU64,
    /// 最后一次游戏连接的时间（unix 秒；0 = 从未有客户端连上）
    pub last_conn: AtomicU64,
    /// 累计 HTTP 请求数（login + update 两个端口）
    pub http_reqs: AtomicU64,
    /// 最近若干个客户端来源地址（accept 时记录，含探测连接）
    pub last_peers: Mutex<VecDeque<String>>,
}

impl RuntimeStats {
    fn note_peer(&self, peer: &str) {
        let mut q = self.last_peers.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= 16 {
            q.pop_front();
        }
        q.push_back(peer.to_string());
    }
    /// 最近客户端来源（新的在前）；用于判断"客户端到底有没有连上来过"
    pub fn peers(&self) -> Vec<String> {
        self.last_peers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .rev()
            .cloned()
            .collect()
    }
}

// The client logs in on one TCP connection (CL_ASK_LOGIN) and then opens a
// second one (CG_CONNECT) for gameplay; the second connection carries no
// account, so remember the last authenticated account of THIS instance to load
// the character row. Per instance rather than a process global, so two running
// 区服 can never resume each other's characters.
pub struct Shared {
    last_account: Mutex<Option<String>>,
    pub stats: RuntimeStats,
    // 跨线程待推包：HTTP 支付线程发货后把 90005 属性刷新排到这里，
    // 对应账号的游戏连接线程在自己的循环里取走并写回 socket。
    // 连接句柄是每连接私有的，HTTP 线程拿不到，只能走队列。
    pending: Mutex<VecDeque<(String, Vec<u8>)>>,
    // 最近一次支付发货的 account -> unix 秒。渠道原版是「请求订单 ->
    // SDK 支付 -> 回调确认」，mock 直接请求即发货，客户端一次点击会因
    // 充值面板 cell 布局重叠向多个商品各发一次 transaction，连点/扫动
    // 更会重复加钻石；3 秒窗口内同一账号只发一次（任意商品）。
    last_grant: Mutex<HashMap<String, u64>>,
    /// 在线账号 -> (region, 最近活跃秒, 当前视野矩形)。AI/世界事件用它决定把
    /// 2008 推给谁、按哪块地平线下发；账号在连接线程 load 后注册，连接结束时注销。
    /// 矩形是 cmd 5 (GET_WORLD_INFO) 请求里的 [x0,x1,y0,y1]，客户端只在拖动镜头
    /// 时才重发，所以它代表「玩家此刻正在看哪块地」。没有矩形时回落到主城视野。
    online: Mutex<HashMap<String, (i32, u64, Option<(i32, i32, i32, i32)>)>>,
    /// 需要从磁盘重载的账号（被 PvP 抢地等跨线程改动）。
    reload: Mutex<HashSet<String>>,
    /// 每州最后一次世界广播时间：AI 连续攻城时把 2008/90005 合并到 3 秒一次，
    /// 否则每个动作都推 30KB，会把在线玩家的待推队列打爆。
    pub(crate) last_broadcast: Mutex<HashMap<i32, u64>>,
    /// 角色数据目录：视野矩形要落盘（data/view_rect.txt），否则服务重启后
    /// 客户端地形缓存还在、不会再发 cmd 5，心跳就会退回主城视野。
    data_dir: String,
    /// 在途的「野外行军/打地」军队，按账号存。2008 packet[4] 只画「别人的」
    /// 行军线/旗标/倒计时（自己的军队走 90005 AttrArmy），所以 AI 占地必须
    /// 登记在这里，镜头附近的真人才能看到 AI 打地。
    field_armies: Mutex<HashMap<String, Vec<FieldArmy>>>,
    /// AI 托管的在途行军（按账号）。AI 在独立线程的 UserCtx 上跑，连接线程的
    /// user.marches 里没有它；90005 AttrArmy 必须从这里合并，被托管的账号
    /// 自己才能看到 AI 队伍跑动（别人的行军线走 2008）。
    host_marches: Mutex<HashMap<String, Vec<MarchState>>>,
    /// 托管行军刚发生变化、需要立刻推一次 90005 的账号。AI 线程只写
    /// Shared，连接线程在循环里取走标记并推送，避免玩家要等下一次心跳
    /// （最长 30s）才看到 AI 队伍跑起来。
    host_dirty: Mutex<HashSet<String>>,
    /// 关闭托管时交接给连接线程的在途行军。AI 线程写、连接线程在 reload
    /// 之后合并进 user.marches——直接写进 AI 线程自己的 UserCtx 没用，
    /// request_reload 触发的 reload_from_disk 会把 user.marches 清空，
    /// 队伍照样凭空消失。
    pending_marches: Mutex<HashMap<String, Vec<MarchState>>>,
    /// 每个在线账号上次广播过的 90005 城市行指纹：
    /// account -> (视野矩形, 上次全量时间, wid -> 行内容 hash)。
    /// 打地广播只推新增/变化的地块行（82 块地全量 ≈ 55KB），否则 AI
    /// 每打一次地就把在线玩家的主线程占满，表现为界面卡。
    pub(crate) last_city_push: Mutex<HashMap<String, ((i32, i32, i32, i32), u64, HashMap<i32, u64>)>>,
}

/// 2008 packet[4] 的一行（12 字段，见 TerrainData.receiveData）：
/// [armyid, state, userid, user_name, union_name, wid_from, wid_to,
///  begin_time, end_time, army_group_id, center_wid, alert_decease_rate]
/// state 取 CommonData.armyState：去程 1=chuzhenging、返程 4=returning。
/// 方向纯由 wid_from/wid_to 决定，客户端 createLineSign 不再翻转。
#[derive(Clone, Copy, Debug)]
pub struct FieldArmy {
    pub army_id: i32,
    pub state: i32,
    pub user_id: i32,
    pub wid_from: i32,
    pub wid_to: i32,
    pub begin: u32,
    pub end: u32,
}

impl Default for Shared {
    fn default() -> Self {
        Self::new("data")
    }
}

impl Shared {
    pub fn new(data_dir: &str) -> Self {
        Shared {
            last_account: Mutex::new(None),
            stats: RuntimeStats::default(),
            pending: Mutex::new(VecDeque::new()),
            last_grant: Mutex::new(HashMap::new()),
            online: Mutex::new(HashMap::new()),
            reload: Mutex::new(HashSet::new()),
            last_broadcast: Mutex::new(HashMap::new()),
            data_dir: data_dir.to_string(),
            field_armies: Mutex::new(HashMap::new()),
            host_marches: Mutex::new(HashMap::new()),
            host_dirty: Mutex::new(HashSet::new()),
            pending_marches: Mutex::new(HashMap::new()),
            last_city_push: Mutex::new(HashMap::new()),
        }
    }

    /// 连接登录后登记在线（region 用于世界视图定向推送）。
    pub fn note_online(&self, account: &str, region: i32) {
        let mut m = self.online.lock().unwrap_or_else(|e| e.into_inner());
        // 保留已有的视野矩形：客户端重连 / 重登不会立刻发 cmd 5，
        // 丢掉矩形会让重连后的第一次世界广播退回主城视野。
        let rect = m
            .get(account)
            .and_then(|(_, _, r)| *r)
            .or_else(|| load_view_rect(&self.data_dir, account));
        m.insert(account.to_string(), (region, unix_now(), rect));
        if m.len() > 512 {
            let now = unix_now();
            m.retain(|_, (_, t, _)| now.saturating_sub(*t) < 3600);
        }
    }

    /// 记录某账号当前的视野矩形（来自 cmd 5）。世界广播按这块地取 2008/90005，
    /// 玩家正在看 AI 片区时，AI 的扩张才会实时出现在画面上。
    /// 同时落盘：客户端地形缓存不会因服务重启而清空，重连后不会再发 cmd 5，
    /// 没有这份记录心跳就会把主城 ±8 的旧视野当成「玩家当前视野」。
    pub fn note_view(&self, account: &str, rect: (i32, i32, i32, i32)) {
        {
            let mut m = self.online.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = m.get_mut(account) {
                e.2 = Some(rect);
            }
        }
        save_view_rect(&self.data_dir, account, rect);
    }

    /// 读取某账号最近一次上报的视野矩形（cmd 5）。心跳等定时重推也按这块地
    /// 取 2008，否则玩家把镜头停在 AI 片区时，心跳会把主城 ±8 的旧视野推回来。
    pub fn view_of(&self, account: &str) -> Option<(i32, i32, i32, i32)> {
        let m = self.online.lock().unwrap_or_else(|e| e.into_inner());
        m.get(account).and_then(|(_, _, r)| *r)
    }

    /// 请求某账号在下一次循环从磁盘重载（跨线程改动后调用）。
    pub fn request_reload(&self, account: &str) {
        let mut m = self.reload.lock().unwrap_or_else(|e| e.into_inner());
        m.insert(account.to_string());
    }

    pub fn take_reload(&self, account: &str) -> bool {
        let mut m = self.reload.lock().unwrap_or_else(|e| e.into_inner());
        m.remove(account)
    }

    pub fn note_offline(&self, account: &str) {
        let mut m = self.online.lock().unwrap_or_else(|e| e.into_inner());
        m.remove(account);
    }

    /// 某州的在线账号（世界变化时只推给同州玩家），带上各自的视野矩形。
    pub fn online_in_region(&self, region: i32) -> Vec<(String, Option<(i32, i32, i32, i32)>)> {
        let m = self.online.lock().unwrap_or_else(|e| e.into_inner());
        m.iter()
            .filter(|(_, (r, _, _))| *r == region)
            .map(|(a, (_, _, rect))| (a.clone(), *rect))
            .collect()
    }

    /// 覆盖某账号的在途行军（AI 与人共用）。调用点必须覆盖所有会改变
    /// user.marches 的地方，否则 2008 packet[4] 会残留已归队的军队。
    pub fn set_field_armies(&self, account: &str, list: Vec<FieldArmy>) {
        let mut m = self
            .field_armies
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            m.remove(account);
        } else {
            m.insert(account.to_string(), list);
        }
        if m.len() > 512 {
            m.retain(|_, v| !v.is_empty());
        }
    }

    /// 覆盖某账号的 AI 托管在途行军（90005 AttrArmy 的补充数据源）。
    /// 空列表表示当前没有托管行军（清理残留）。
    pub fn set_host_marches(&self, account: &str, list: Vec<MarchState>) {
        let mut m = self
            .host_marches
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            m.remove(account);
        } else {
            m.insert(account.to_string(), list);
        }
    }

    /// 读取某账号的 AI 托管在途行军。
    pub fn host_marches(&self, account: &str) -> Vec<MarchState> {
        self.host_marches
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(account)
            .cloned()
            .unwrap_or_default()
    }

    /// 交接给连接线程的在途行军（关闭托管时由 AI 线程写入）。空列表表示
    /// 没有交接（同时清掉残留）。
    pub fn set_pending_marches(&self, account: &str, list: Vec<MarchState>) {
        let mut m = self
            .pending_marches
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            m.remove(account);
        } else {
            m.insert(account.to_string(), list);
        }
    }

    /// 取走交接的行军（没有则 None）。
    pub fn take_pending_marches(&self, account: &str) -> Option<Vec<MarchState>> {
        let mut m = self
            .pending_marches
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        m.remove(account)
    }

    /// 标记某账号的托管行军刚变化，连接线程下一次循环会立刻推 90005。
    pub fn mark_host_dirty(&self, account: &str) {
        if account.is_empty() {
            return;
        }
        self.host_dirty
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(account.to_string());
    }

    /// 取走「托管行军变化」标记（没有则 false）。
    pub fn take_host_dirty(&self, account: &str) -> bool {
        self.host_dirty
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(account)
    }

    /// 全部在途行军（用于 2008 packet[4] 下发）。
    pub fn field_armies(&self) -> Vec<(String, FieldArmy)> {
        let m = self
            .field_armies
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        m.iter()
            .flat_map(|(a, v)| v.iter().map(move |f| (a.clone(), *f)))
            .collect()
    }

    /// 把一个已编码的游戏包排到指定账号的待推队列。
    pub fn queue_for(&self, account: &str, pkt: Packet) {
        let raw = pkt.encode();
        let mut q = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() > 24 {
            q.pop_front();
        }
        q.push_back((account.to_string(), raw));
    }

    /// 取走该账号的全部待推包（没有则返回空）。
    pub fn drain_for(&self, account: &str) -> Vec<Vec<u8>> {
        let mut q = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut out = Vec::new();
        let mut i = 0;
        while i < q.len() {
            if q[i].0 == account {
                out.push(q.remove(i).map(|(_, raw)| raw).unwrap_or_default());
            } else {
                i += 1;
            }
        }
        out
    }

    /// 支付发货防抖：同一账号 3 秒内只允许发货一次（不限商品）。
    /// 客户端一次点击常向多个商品各发一次 transaction，窗口内只认第一笔。
    /// 返回 true = 放行（首次），false = 窗口内重复请求，应忽略。
    pub fn claim_grant(&self, account: &str) -> bool {
        let now = unix_now();
        let mut m = self.last_grant.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = m.get(account) {
            if now.saturating_sub(*t) < 3 {
                return false;
            }
        }
        m.insert(account.to_string(), now);
        if m.len() > 256 {
            m.retain(|_, t| now.saturating_sub(*t) < 60);
        }
        true
    }

    /// 游戏连接开始收发数据（首个字节到达时才调用；空探测连接不计入）。
    pub fn note_conn_open(&self) {
        self.stats.conn_active.fetch_add(1, Ordering::Relaxed);
        self.stats.conn_total.fetch_add(1, Ordering::Relaxed);
        self.stats.last_conn.store(unix_now(), Ordering::Relaxed);
    }
    pub fn note_conn_close(&self) {
        let _ = self.stats.conn_active.fetch_update(
            Ordering::Relaxed,
            Ordering::Relaxed,
            |v| Some(v.saturating_sub(1)),
        );
    }
    pub fn note_http(&self) {
        self.stats.http_reqs.fetch_add(1, Ordering::Relaxed);
    }
    pub fn note_peer(&self, peer: &str) {
        self.stats.note_peer(peer);
    }

    pub(crate) fn remember(&self, account: &str) {
        *self.last_account.lock().unwrap_or_else(|e| e.into_inner()) = Some(account.to_string());
    }

    pub(crate) fn last(&self) -> Option<String> {
        self.last_account
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}
// AttrUser.cityWid is a world id: x * 10000 + y. The client derives the camera
// target from UserData.getMainPosition(), which falls back to this wid, so a
// wid of 1 parks the view on the map corner where nothing is drawn.
pub(crate) const DEFAULT_CITY_X: i32 = 290;
pub(crate) const DEFAULT_CITY_Y: i32 = 290;

