//! 客户端 JSON 参数原语。
//!
//! 客户端的 `CGJsonCmd` 体是「数组形态的松 JSON」：元素可以是字符串、数字、
//! 嵌套数组，而且**不能**假定严格合法（线上抓到过截断、单引号、多余尾逗号）。
//! 所以这里用字符扫描器而不是 serde_json：拿第 n 个顶层元素就够，出错也只是
//! 返回 None，不会让整条连接因为一个畸形包而中断。

/// 取顶层数组的第 `idx` 个元素原文（保留引号与嵌套括号）。
pub fn json_elem_at(s: &str, idx: usize) -> Option<String> {
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut cur = String::new();
    let mut n = 0usize;
    for ch in s.chars() {
        if in_str {
            cur.push(ch);
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                if depth >= 1 {
                    cur.push(ch);
                }
            }
            '[' | '{' => {
                if depth >= 1 {
                    cur.push(ch);
                }
                depth += 1;
            }
            ']' | '}' => {
                depth -= 1;
                if depth >= 1 {
                    cur.push(ch);
                }
            }
            ',' if depth == 1 => {
                if n == idx {
                    let t = cur.trim();
                    return if t.is_empty() { None } else { Some(t.to_string()) };
                }
                n += 1;
                cur.clear();
            }
            ',' => {
                if depth > 1 {
                    cur.push(ch);
                }
            }
            c => {
                if depth >= 1 {
                    cur.push(c);
                }
            }
        }
    }
    if n == idx {
        let t = cur.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

/// 第 `idx` 个元素当字符串解读；不是带引号的字符串则返回 None。
pub fn json_string_at(s: &str, idx: usize) -> Option<String> {
    let elem = json_elem_at(s, idx)?;
    let t = elem.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        Some(unescape_json(&t[1..t.len() - 1]))
    } else {
        None
    }
}

/// 第 `idx` 个元素当整数解读；取不到时退化为「文本里第一个整数」，
/// 兼容对象形态的请求体（`{"id":12}` 这类没有数组结构的包）。
pub fn json_int_at(s: &str, idx: usize) -> Option<i64> {
    if let Some(elem) = json_elem_at(s, idx) {
        if let Ok(v) = elem.trim().parse::<i64>() {
            return Some(v);
        }
    }
    let mut num = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || (ch == '-' && num.is_empty()) {
            num.push(ch);
        } else if !num.is_empty() {
            break;
        }
    }
    num.parse().ok()
}

/// 解析征兵面板下发的 `[recruitType, [[heroUid, num], ...]]`。
/// ArmyConscriptUtil.requestNewAddRecruit 的请求体就是这个形状；
/// 旧入口 ARMY_RECRUIT(33) 也可能只带 `[]`，此时返回空表示「按需补满」。
pub fn json_conscript_reqs(text: &str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let Some(start) = text.find("[[") else { return out };
    // 从列表的第一个 '[' 开始数括号，找出与它配对的 ']'。
    // 原实现从 start+1 起数，深度在**第一对**的 ']' 就归零，多张卡一次下发时
    // 后面的对全部被截掉（征兵少招、且无任何报错）。
    let inner = &text[start..];
    let mut depth = 0i32;
    let mut end = inner.len();
    for (i, c) in inner.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end = i;
                    break;
                }
            }
            _ => {}
        }
    }
    for pair in inner[1..end].split("],[") {
        let nums: Vec<i32> = pair
            .split(|c: char| !c.is_ascii_digit() && c != '-')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse().ok())
            .collect();
        if nums.len() >= 2 {
            out.push((nums[0], nums[1]));
        }
    }
    out
}

pub fn unescape_json(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('/') => out.push('/'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

pub fn escape_json(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// CLAskLogin login_info is `[0,"10001",[...],...]`; the account id is element 1.
/// 老账号可能是数字，取不到就退回夹具默认的 `10001`。
pub fn parse_account(info: &str) -> String {
    if let Some(acc) = json_string_at(info, 1) {
        return acc;
    }
    if let Some(n) = json_int_at(info, 1) {
        return n.to_string();
    }
    "10001".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_top_level_elements_and_skips_nested_commas() {
        let body = r#"[0,"10001",[[1,2],[3,4]],{"a":1,"b":2},7]"#;
        assert_eq!(json_elem_at(body, 0).as_deref(), Some("0"));
        assert_eq!(json_string_at(body, 1).as_deref(), Some("10001"));
        assert_eq!(json_elem_at(body, 2).as_deref(), Some("[[1,2],[3,4]]"));
        assert_eq!(json_elem_at(body, 3).as_deref(), Some(r#"{"a":1,"b":2}"#));
        assert_eq!(json_int_at(body, 4), Some(7));
        assert_eq!(json_elem_at(body, 9), None);
    }

    #[test]
    fn parse_account_reads_string_int_or_falls_back() {
        assert_eq!(parse_account(r#"[0,"10001",[]]"#), "10001");
        assert_eq!(parse_account(r#"[0,20002,[]]"#), "20002");
        assert_eq!(parse_account("[]"), "10001");
    }

    #[test]
    fn escape_and_unescape_roundtrip() {
        let raw = "a\"b\\c\nd";
        let esc = escape_json(raw);
        assert!(!esc.contains('\n'));
        assert_eq!(unescape_json(&esc), raw);
    }

    #[test]
    fn conscript_reqs_parses_pairs() {
        let body = "[1,[[11,50],[12,80]]]";
        assert_eq!(json_conscript_reqs(body), vec![(11, 50), (12, 80)]);
        assert!(json_conscript_reqs("[]").is_empty());
    }
}
