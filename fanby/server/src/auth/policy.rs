//! 准入规则（纯函数）。

/// 登录被拒的原因。`reason()` 直接用于日志，方便事后追「为什么进不来」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deny {
    /// AI 托管号：只由服务端模拟器驱动，不接受真人登录（防顶号/改档）。
    Ai,
    /// 账号被封禁（characters.txt 第 12 列 banned=1）。
    Banned,
}

impl Deny {
    pub fn reason(self) -> &'static str {
        match self {
            Deny::Ai => "AI account is not loginable",
            Deny::Banned => "account is banned",
        }
    }
}

/// 游戏登录准入。`banned` 取自该账号在存档里的封禁位。
///
/// 空账号不在这里拦：客户端首次登录会先发一次空 account 探活，
/// 拦掉会让它卡在标题页（历史回归踩过）。
pub fn check_login(account: &str, banned: bool) -> Result<(), Deny> {
    if account.starts_with("ai_") {
        return Err(Deny::Ai);
    }
    if banned {
        return Err(Deny::Banned);
    }
    Ok(())
}

/// 管理端能否新增管理员：第一个管理员必须从本机注册，之后只有本机才能加人。
pub fn may_register_admin(existing: usize, is_loopback: bool) -> bool {
    existing == 0 || is_loopback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_accounts_are_not_loginable() {
        assert_eq!(check_login("ai_10001", false), Err(Deny::Ai));
        // 只有前缀命中才算 AI 号
        assert_eq!(check_login("player_ai_1", false), Ok(()));
    }

    #[test]
    fn banned_account_is_denied_but_empty_probe_passes() {
        assert_eq!(check_login("10001", true), Err(Deny::Banned));
        assert_eq!(check_login("10001", false), Ok(()));
        assert_eq!(check_login("", false), Ok(()));
    }

    #[test]
    fn first_admin_may_register_from_anywhere_then_only_loopback() {
        assert!(may_register_admin(0, false));
        assert!(may_register_admin(2, true));
        assert!(!may_register_admin(2, false));
    }
}
