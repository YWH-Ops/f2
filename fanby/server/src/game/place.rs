// 地名（城池名 / 州郡名）——阵地要塞命名用。
//
// 数据来自客户端资源，由 _peek/gen_server_tables.py 生成：
//   data/city_names.txt    wid \t param \t region \t name（只含 city_type 8 的具名城）
//   data/region_names.txt  region \t 州名（langcn zhouming_XX）
//
// city_type 9 的据点名字全是「要塞 / 军营」这类通用词，不参与命名，
// 否则每个前线要塞都会叫「黑风08军营」。
use std::collections::HashMap;
use std::sync::OnceLock;

/// 判定「周边有城」的半径（格，切比雪夫距离）。要塞一般建在攻城圈内，
/// 12 格足够覆盖城区，又不会把远处无名的城算进来。
pub const CITY_RADIUS: i32 = 12;

struct CityRow {
    wid: i32,
    region: i32,
    name: &'static str,
}

static CITIES: OnceLock<Vec<CityRow>> = OnceLock::new();
static REGIONS: OnceLock<HashMap<i32, &'static str>> = OnceLock::new();

fn cities() -> &'static [CityRow] {
    CITIES.get_or_init(|| {
        let mut rows = Vec::new();
        for line in include_str!("../../data/city_names.txt").lines() {
            let l = line.split('#').next().unwrap_or("").trim_end();
            if l.is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 4 {
                continue;
            }
            rows.push(CityRow {
                wid: f[0].trim().parse().unwrap_or(0),
                region: f[2].trim().parse().unwrap_or(0),
                name: f[3].trim(),
            });
        }
        rows
    })
}

fn regions() -> &'static HashMap<i32, &'static str> {
    REGIONS.get_or_init(|| {
        let mut m = HashMap::new();
        for line in include_str!("../../data/region_names.txt").lines() {
            if line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 2 {
                continue;
            }
            if let Ok(r) = f[0].trim().parse::<i32>() {
                m.insert(r, f[1].trim());
            }
        }
        m
    })
}

fn cheb(a: i32, b: i32) -> i32 {
    let (ax, ay) = (a / 10000, a % 10000);
    let (bx, by) = (b / 10000, b % 10000);
    (ax - bx).abs().max((ay - by).abs())
}

/// 半径内最近的具名城池：(城名, 城所属州)。
pub fn nearest_city(wid: i32, max_r: i32) -> Option<(&'static str, i32)> {
    let mut best: Option<(i32, &'static str, i32)> = None;
    for c in cities() {
        let d = cheb(wid, c.wid);
        if d > max_r {
            continue;
        }
        if best.map(|(bd, _, _)| d < bd).unwrap_or(true) {
            best = Some((d, c.name, c.region));
        }
    }
    best.map(|(_, name, region)| (name, region))
}

pub fn region_name(region: i32) -> Option<&'static str> {
    regions().get(&region).copied()
}

/// 要塞名里的地名部分：周边有城用城名，否则用州郡名（州名优先取城所属州，
/// 无城时回落到角色所在州）。
pub fn place_of(wid: i32, fallback_region: i32) -> Option<String> {
    if let Some((name, _)) = nearest_city(wid, CITY_RADIUS) {
        return Some(name.to_string());
    }
    region_name(fallback_region).map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barao_city_and_region_names() {
        println!(
            "cities={} first={:?} regions={}",
            cities().len(),
            cities().first().map(|c| (c.wid, c.name)),
            regions().len()
        );
        // (103,874) 巴劳：用户举例的那座城，必须能从 wid 拼出来。
        assert_eq!(nearest_city(1030874, CITY_RADIUS).map(|(n, _)| n), Some("巴劳"));
        // 巴劳隔壁一格（前线要塞常见位置）仍然归属巴劳。
        assert_eq!(nearest_city(1030872, CITY_RADIUS).map(|(n, _)| n), Some("巴劳"));
        assert_eq!(region_name(10), Some("安提普斯"));
    }
}
