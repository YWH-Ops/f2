# -*- coding: utf-8 -*-
"""生成修仙版战斗配置与客户端改名映射。

输入：
  server/data/hero_skill.txt      原版武将/技能表（保留 id、quality、skill_type）
  _peek/decrypted/.../*.dis       客户端语言表（取原名长度，保证原地等长替换）

输出：
  server/data/xianxia.txt         服务端修仙战斗配置
  server/data/xianxia_names.txt   客户端改名映射：key<TAB>id<TAB>old<TAB>new

原则：heroid / skillid 永不改变，只换显示名与规则。
"""
import os
import re
import sys

sys.stdout.reconfigure(encoding="utf-8")

ROOT = r"E:\f2\fanby"
HERO_SKILL = os.path.join(ROOT, "server", "data", "hero_skill.txt")
LANG_DIS = os.path.join(
    ROOT, "_peek", "decrypted", "1a22d49db891",
    "5atP0l88Qie9z4462911048d121114EB47748W08l4H6.dis",
)
OUT_CFG = os.path.join(ROOT, "server", "data", "xianxia.txt")
OUT_NAMES = os.path.join(ROOT, "server", "data", "xianxia_names.txt")

SURNAMES = list("青玄云夜墨凌风叶楚柳萧沈谢顾江白苏陆寒慕容")
GIVEN = list("霄尘衍真阳宸曦岚渊辰烨霖砚秋霜寒松竹泉岳川漠羽音律幻绝清虚灵明")
TITLES = list("子真人散人上人仙君道尊客主")

ASCII_HEAD = ["QING", "XUAN", "YUN", "YE", "MO", "LING", "FENG", "YE",
              "CHU", "LIU", "XIAO", "SHEN", "XIE", "GU", "JIANG", "BAI",
              "SU", "LU", "HAN", "MU"]
ASCII_TAIL = ["XIAO", "CHEN", "YAN", "ZHEN", "YANG", "CHEN", "XI", "LAN",
              "YUAN", "CHEN", "YE", "LIN", "YAN", "QIU", "SHUANG", "HAN",
              "SONG", "ZHU", "QUAN", "YU"]
ELEMENTS = list("金木水火土")
ACTS = list("斩诀印咒术掌剑雷炎霜风山海星月云碑轮钟鼎")
DESC_BASE = "以五行灵力引动术法，伤敌疗己，境界越高威力越强。"
HERO_DESC_BASE = "修仙英雄，精通五行术法与心法，擅长攻守进退。"


def mix(seed):
    x = (seed | 1) & 0xFFFFFFFF
    for _ in range(4):
        x ^= (x << 13) & 0xFFFFFFFF
        x ^= x >> 17
        x ^= (x << 5) & 0xFFFFFFFF
    return x


def cn_name(seed, length, used):
    if length <= 0:
        return ""
    r = mix(seed)
    for attempt in range(2000):
        s = SURNAMES[(r + attempt) % len(SURNAMES)]
        if len(s) > length:
            s = s[:length]
        rest = length - len(s)
        chars = []
        for k in range(rest):
            pool = TITLES if k == rest - 1 and rest >= 2 else GIVEN
            chars.append(pool[(r // 7 + attempt * 31 + k * 17) % len(pool)])
        out = s + "".join(chars)
        out = out[:length]
        if out not in used:
            used.add(out)
            return out
    raise RuntimeError("no unique name")


def ascii_name(seed, length, used):
    r = mix(seed)
    alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    for attempt in range(2000):
        if length <= 2:
            v = (r + attempt * 131) % (len(alphabet) ** length)
            out = ""
            for _ in range(length):
                out = alphabet[v % len(alphabet)] + out
                v //= len(alphabet)
        else:
            h = ASCII_HEAD[(r + attempt) % len(ASCII_HEAD)]
            t = ASCII_TAIL[(r // 11 + attempt * 7) % len(ASCII_TAIL)]
            out = (h + t)
            if len(out) < length:
                out += ASCII_TAIL[(r // 3 + attempt) % len(ASCII_TAIL)]
            out = out[:length].upper()
        if out not in used:
            used.add(out)
            return out
    raise RuntimeError("no unique ascii name")


def skill_name(seed, length, used):
    if length <= 0:
        return ""
    r = mix(seed)
    prefix_pool = ELEMENTS + ACTS
    suffix_pool = ACTS + list("真玄灵元虚清太极无上")
    for attempt in range(5000):
        if length == 1:
            out = prefix_pool[(r + attempt) % len(prefix_pool)]
        else:
            out = prefix_pool[(r + attempt) % len(prefix_pool)]
            out += suffix_pool[(r // 3 + attempt * 13) % len(suffix_pool)]
            k = 0
            while len(out) < length:
                out += suffix_pool[(r // 5 + attempt * 7 + k * 11) % len(suffix_pool)]
                k += 1
            out = out[:length]
        if out not in used:
            used.add(out)
            return out
    raise RuntimeError("no unique skill name")


def fit(base, length):
    if length <= 0:
        return ""
    if len(base) >= length:
        return base[:length]
    return (base * ((length // len(base)) + 1))[:length]


def parse_language_originals():
    out = {}
    with open(LANG_DIS, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    for i, line in enumerate(lines[:-1]):
        m = re.search(r'initprop\s+"((?:Hero|HeroDes|Skill|SkillDes)_\d+)"', line)
        if not m:
            continue
        sm = re.search(r'string\s+"(.*)"\s*$', lines[i - 1])
        if sm:
            out[m.group(1)] = sm.group(1)
    return out


def parse_source():
    heroes = {}
    skills = {}
    with open(HERO_SKILL, encoding="utf-8") as f:
        for line in f:
            p = line.split()
            if not p:
                continue
            if p[0] == "hero" and len(p) >= 6:
                heroes[int(p[1])] = {
                    "quality": int(p[2]),
                    "type": int(p[5]),
                }
            elif p[0] == "skill" and len(p) >= 4:
                skills[int(p[1])] = {"type": int(p[3]), "quality": int(p[2])}
    return heroes, skills


def main():
    heroes, skills = parse_source()
    originals = parse_language_originals()
    used_hero = set()
    used_skill = set()
    old_map = {}

    cfg = [
        "# 修仙版战斗配置（gen_xianxia_data.py 生成，id 与原版严格一致）",
        "# xhero <heroid> <realm:1..7> <element:0金1木2水3火4土> <root:1..5> <artifact:1..7> <formation:1..7>",
        "# xskill <skillid> <kind:0攻1治2增益3减益4护盾> <element> <power> <mana> <target:0敌单1友单2敌群3友群4自身> <duration>",
    ]
    names = ["# key<TAB>id<TAB>old<TAB>new"]

    for hid in sorted(heroes):
        h = heroes[hid]
        r = mix(hid)
        realm = max(1, min(7, h["quality"] - 2))
        element = (r + h["type"]) % 5
        root = max(1, min(5, h["quality"] - 1))
        artifact = 1 + (r // 7) % 7
        formation = 1 + (r // 13) % 7
        cfg.append(f"xhero {hid} {realm} {element} {root} {artifact} {formation}")

        for prefix, base in (("Hero", None), ("HeroDes", HERO_DESC_BASE)):
            key = f"{prefix}_{hid}"
            old = originals.get(key)
            if not old:
                continue
            if old in old_map:
                new = old_map[old]
            elif old.isascii():
                new = ascii_name(hid, len(old), used_hero)
            else:
                new = cn_name(hid, len(old), used_hero)
            if base is not None:
                new = fit(base, len(old))
            old_map[old] = new
            names.append(f"{prefix}\t{hid}\t{old}\t{new}")

    for sid in sorted(skills):
        s = skills[sid]
        r = mix(sid)
        kind = {1: 1, 2: 3, 3: 0, 4: 4}.get(s["type"], 0)
        if s["type"] == 3 and (r % 11) == 0:
            kind = 2
        element = (r // 3) % 5
        power = max(60, min(180, 80 + s["quality"] * 7 + sid % 40))
        mana = 15 + sid % 25
        target = {0: 0, 1: 1, 2: 0, 3: 3, 4: 4}.get(kind, 0)
        if kind in (2, 4):
            target = 4 if (r % 2) else 1
        duration = 2 + sid % 3
        cfg.append(
            f"xskill {sid} {kind} {element} {power} {mana} {target} {duration}"
        )

        for prefix, base in (("Skill", None), ("SkillDes", DESC_BASE)):
            key = f"{prefix}_{sid}"
            old = originals.get(key)
            if not old:
                continue
            if old in old_map:
                new = old_map[old]
            elif old.isascii():
                new = ascii_name(sid, len(old), used_skill)
            else:
                new = skill_name(sid, len(old), used_skill)
            if base is not None:
                new = fit(base, len(old))
            old_map[old] = new
            names.append(f"{prefix}\t{sid}\t{old}\t{new}")

    with open(OUT_CFG, "w", encoding="utf-8") as f:
        f.write("\n".join(cfg) + "\n")
    with open(OUT_NAMES, "w", encoding="utf-8") as f:
        f.write("\n".join(names) + "\n")
    print(f"wrote {OUT_CFG} ({len(cfg) - 3} rules)")
    print(f"wrote {OUT_NAMES} ({len(names) - 1} names)")


if __name__ == "__main__":
    main()
