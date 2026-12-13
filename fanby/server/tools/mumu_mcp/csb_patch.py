"""Patch English design-placeholder texts in CSB layout JSONs inside the
installed APK with Chinese equivalents (user-facing fix for 战报/经验转换 等界面).

Pipeline: decode (rc4+zlib) -> replace text values -> re-encode -> rebuild APK
(keep original headers, drop META-INF) -> jarsigner with debug keystore.
"""
import os
import shutil
import sys
import zipfile
import zlib

sys.path.insert(0, r"E:\f2\fanby\server\tools\mumu_mcp")
from _ui import load_root, get_children, get_opts

APK_SRC = r"E:\f2\fanby\_peek\installed_now.apk"
APK_DST = r"E:\f2\fanby\server\tools\mumu_mcp\stardust_cn.apk"


def rc4(key, data):
    S = list(range(256))
    j = 0
    for i in range(256):
        j = (j + S[i] + key[i % len(key)]) & 255
        S[i], S[j] = S[j], S[i]
    i = j = 0
    out = bytearray()
    for b in data:
        i = (i + 1) & 255
        j = (j + S[i]) & 255
        S[i], S[j] = S[j], S[i]
        out.append(b ^ S[(S[i] + S[j]) & 255])
    return bytes(out)


# exact-string English -> Chinese, applied globally
DICT = {
    "Text Label": "",
    "Label Text": "",
    "AABB": "",
    "dfdf": "",
    "MYSTERY OF SLOW DOWN": "技能名称",
    "WELCOME TO [STARDUST]": "欢迎来到[星尘]",
    "HERO CARD": "英雄卡",
    "HERO CARD PACK": "英雄卡包",
    "Hero Biography": "英雄简介",
    "Hero's name": "英雄名称",
    "BLADE OF CORROSION": "英雄名称",
    "HEROES": "英雄",
    "RARITY": "稀有度",
    "ARMS": "兵种",
    "Arms": "兵种",
    "Type": "类型",
    "TYPE": "类型",
    "Active": "主动",
    "ACTIVE": "主动",
    "Range": "距离",
    "RANGE": "距离",
    "Target": "目标",
    "TARGET": "目标",
    "Rate": "概率",
    "RATE": "概率",
    "Enemy units [multiple][Within effective range3 targets within effective range3]": "敌军单位",
    "EXISTING": "已研究",
    "Research materials": "研究材料",
    "Wrong Aim": "目标错误",
    "NO REPORT YET": "暂无战报",
    "PERSONAL": "全部",
    "CURRENT": "当前",
    "CARD": "卡牌",
    "Card": "卡牌",
    "ADD CARD": "添加卡牌",
    "Add Card": "添加卡牌",
    "DETACHABLE SKILLS": "可拆解技能",
    "SELECTED MATERIALS": "已选素材",
    "Summon": "召唤",
    "(Higher tier, higher skill level, more experience.) higher skill level": "稀有度越高、技能等级越高，经验越多",
    "Lack of material to do something": "素材不足",
    "(Consuming": "（消耗已觉醒英雄卡不返还素材）",
    "TILES(Lv.1)(1024,768)": "地块(Lv.1)(1024,768)",
    "FREQUENCY": "连续",
    "DEFESAND": "守军",
    "Defenders": "守军",
    "Defender": "守军",
    "DEFENDERS": "守军",
    "The Syndicate": "公会",
    "DRAW": "平局",
    "TERRITORIES LOST": "失去领地",
    "BATTLE STATUS ": "战斗状态",
    "WIN": "胜利",
    "Win": "胜利",
    "DMG": "伤害",
    "Skill DMG": "技能伤害",
    "ATTACK": "攻击",
    "PREWAR": "战前",
    "ATTACK RANGE": "攻击距离",
    "SOLDIERS": "兵力",
    "STAMINA": "体力",
    "FACTION": "阵营",
    "DEFENSE": "防御",
    "DEFENCE": "防御",
    "WISDOM": "智力",
    "SPEED": "速度",
    "SIEGE": "攻城",
    "POINT": "点数",
    "ARCHER": "弓兵",
    "Adding attribute": "增加属性",
    "attribute": "属性",
    "AWAKEN": "觉醒",
    "Lineup": "阵容",
    "SKILL": "技能",
    "PROTECT": "援护",
    "Recommend": "推荐",
    "Rear": "后排",
    "REAR": "后排",
    "Front": "前排",
    "FRONT": "前排",
    "Middle": "中排",
    "MIDDLE": "中排",
    "HAVE": "拥有",
    "STRENGTHEN REQUIREMENTS": "强化需求",
    "Require:": "需要：",
    "LV.5": "Lv.5",
    "LV.6": "Lv.6",
    "LV.12-15": "Lv.12-15",
    "LV.3": "Lv.3",
    "LV": "Lv",
    "MEMBER": "成员",
    "Members": "成员",
    "Member": "成员",
    "State": "状态",
    "STATE": "状态",
    "DEFAULT": "默认",
    "CITY HALL": "市政厅",
    "Might": "战力",
    "POWER": "战力",
    "GUILD": "公会",
    "Guild": "公会",
    "CLAN": "家族",
    "COMMANDER HALL LV.3": "领主大厅 Lv.3",
    "Commander hall Lv.3": "领主大厅 Lv.3",
    "BARRACK LV.3": "兵营 Lv.3",
    "GAME CENTER": "游戏中心",
    "LOGIN REWARD": "登录奖励",
    "SETTING": "设置",
    "SETTINGS": "设置",
    "NEW": "新",
    "NEW FUNCTION AVILABLE": "新功能开放",
    "NEW FUNCTION AVAILABLE": "新功能上线",
    "30/PAGE": "30/页",
    "RECRUIT": "招募",
    "REWARD": "奖励",
    "REWARDS": "奖励",
    "THE AWARD": "奖励",
    "PRODUCTION": "生产",
    "CONTRIBUTION": "贡献",
    "OFFICIAL": "官员",
    "(OFFICIAL)": "（官员）",
    "EXPLAIN": "说明",
    "INTRODUCE": "介绍",
    "Instruction": "说明",
    "MAX 1234567": "上限 1234567",
    "MAX:20000": "上限：20000",
    "REMAINING": "剩余",
    "/HOUR": "/小时",
    "36/hour": "36/小时",
    "UPKEEP COST": "维持消耗",
    "IN CONSCRIPT": "招募中",
    "March": "行军",
    "March to Lv.1": "行军至 Lv.1",
    "BONUS HERO:": "奖励英雄：",
    "A TOTAL OF 3240": "共 3240",
    "Endurance": "耐久",
    "DURABLE": "耐久",
    "[RECOMMEND]": "[推荐]",
    "RECOMMEND": "推荐",
    "TITLE": "称号",
    "BLANK": "空白",
    "NEARBY": "附近",
    "Far": "远",
    "FIRST TAX": "首税",
    "UNCOLLECT": "未收取",
    "Language": "语言",
    "CREATE": "创建",
    "Goden Bay": "黄金湾",
    "EASY": "简单",
    "NORMAL": "普通",
    "HARD": "困难",
    "NIGHTMARE": "噩梦",
    "INFERNAL": "地狱",
    "Dangerous": "危险",
    "dangerous": "危险",
    "RECORD": "记录",
    "VICTORIES": "胜场",
    "training turns": "练兵轮次",
    "RECENTLY LOGGED IN": "最近登录",
    "SERVER": "服务器",
    "Guard": "守卫",
    "CITY": "城池",
    "GUILD MARK": "公会标志",
    "Lv": "Lv",
    "Cost": "消耗",
    "GROUP": "队伍",
    "GROUP NAME": "队伍名称",
    "Militia": "民兵",
    "LV.3": "Lv.3",
    "Advance consume": "晋升消耗",
    "(Hero)": "（英雄）",
    "Level": "等级",
    "REQUEST CD": "请求冷却",
    "BUILDING": "建筑",
    "Having": "拥有",
    "Speed": "速度",
    "SYSTEM": "系统",
    "ENEMY FORCES": "敌军",
    "UThe main city can be completely moved to an existing sub-city location": "主城可整体迁移至已有分城位置",
    "MANAGEMENT": "管理",
    "Enter": "进入",
    "Construct": "建造",
    "Allocate": "分配",
    "Raid": "突袭",
    "Farming": "屯田",
    "Garrison": "驻防",
    "Training": "练兵",
    "ACCOUNT": "账号",
    "Resources": "资源",
    "PERSONAL CITY": "个人城池",
    "Player Name": "玩家名称",
    "No Kill": "无击杀",
    "MOVE TO CITY": "迁移城市",
    "MIGRATON ADDRESS": "迁移地址",
    "SHADOWCITY": "主城",
    "ShadowCity": "主城",
    'PLEASE ENTER "MOVE THE CITY" BELOW TO CONFIRM THE RELOCATION': "请在下方输入“迁移城市”以确认迁移",
    "Manager": "盟主",
    "Number": "数量",
    "Cool": "酷",
    "Separations of heroses": "英雄拆分",
    "Detail": "详情",
    "COMPLETE": "完成",
    "1.SPANKER'S SCOURGE": "1.斯潘克星",
    "NOT OCCUPIED": "未占领",
    "CREATING TIME": "创建时间",
    "NO GUILD ACHIVED": "无达成公会",
    "Open Ex card pack:Heroes\nin Troubled Time": "开启EX卡包：乱世英雄",
    "Open EX card pack:Heroes in Troubled time": "开启EX卡包：乱世英雄",
    "Exchanging heroes will not losing Soldiers": "交换英雄不会损失士兵",
    "Jumpegg": "JumpEgg",
    "FALLEN": "已陷落",
    "Firs Reward (All members)": "首杀奖励（全员）",
    "Firs Reward (Ranking)": "首杀奖励（排名）",
    "Extermination": "歼灭",
    "REFRESH": "刷新",
    "HOT": "热门",
    "Star-3 Human\nGeneral Hero Pack": "3星人类\n通用英雄卡包",
    "11Group": "11小队",
    "IMMEDIATE": "立即",
    "NAME": "名称",
    "LOC": "位置",
    "Exhausted": "力竭",
    "Kill": "击杀",
    "PURCHASE": "购买",
    "Learned Hero": "已学习英雄",
    "JUMPEGG": "JumpEgg",
    "Season": "赛季",
    "LOCAL": "本地",
    "NUMBER OF CHALLENGES": "挑战次数",
    "SEARCH GUILD": "搜索公会",
    "CENTER": "中心",
    "Eighth": "第八",
    "TROOPS": "部队",
    "EXCHANGE": "交换",
    "FOLLOW UP": "后续",
    "RETURN300%": "返还300%",
    "SEND OUT": "派出",
    "Iron: 0/350": "铁矿：0/350",
    "Iron": "铁矿",
    "INTRODUCE": "介绍",
    "EVENTS": "活动",
    "The Internet is full of cool people;": "互联网上全是酷人；",
    "NOTHING": "暂无",
    "4STARORC, UNDEAD, ELFHERO  +5%": "4星兽人、亡灵、精灵英雄 +5%",
    "DATA": "资料",
    "Lv.1": "Lv.1",
    "spanker's sco...": "斯潘克星...",
    "Human": "人类",
    "Mercenary": "雇佣兵",
    "SKILL TYPE": "技能类型",
    "SKILL": "技能",
}

# per-file (by CSB Name) node-name based replacements (both exact)
PER_FILE_NODE = {
    "ReportInterface": {
        "filter_1": "全部",
        "filter_2": "进攻",
        "filter_3": "防守",
    },
}


def walk_replace(node, repl):
    changed = 0
    opts = get_opts(node)
    if not isinstance(opts, dict):
        return 0
    name = node.get("Name", node.get("name", ""))
    for key in ("text", "LabelText"):
        t = opts.get(key)
        if isinstance(t, str) and t in repl:
            opts[key] = repl[t]
            changed += 1
    for c in get_children(node):
        changed += walk_replace(c, repl)
    return changed


def main():
    zf = zipfile.ZipFile(APK_SRC)
    patched_count = 0
    total_changed = 0
    entry_map = {}
    for info in zf.infolist():
        n = info.filename
        if not n.endswith(".json"):
            continue
        base = os.path.basename(n)
        key = base[0:20:2].encode()
        data = zf.read(n)
        if len(data) < 4 or data[:2] != b"\xef\xfe":
            continue
        header = data[:3]
        try:
            plain = zlib.decompress(rc4(key, data[3:]))
        except Exception as e:
            print("decrypt fail", n, e)
            continue
        # sanity: round-trip (payload = rc4(key, zlib(plain)))
        rt = rc4(key, zlib.compress(plain))
        if rt[:4] != data[3:7]:
            print("round-trip mismatch", n, data[3:7].hex(), rt[:4].hex())

        import io
        import json

        try:
            doc = json.loads(plain.decode("utf-8"))
        except Exception:
            continue
        csb_name = ""
        try:
            csb_name = str(doc.get("Name") or "")
        except Exception:
            pass

        # descend into Content/Content/ObjectData like _ui.load_root
        inner = doc
        if isinstance(inner.get("Content"), dict):
            inner = inner["Content"]
            if isinstance(inner.get("Content"), dict):
                inner = inner["Content"]
            if "ObjectData" in inner:
                inner = inner["ObjectData"]

        repl = dict(DICT)
        node_repl = PER_FILE_NODE.get(csb_name, {})
        changed = walk_replace(inner, repl)

        def node_pass(node):
            nonlocal changed
            name = node.get("Name", node.get("name", ""))
            ans = 0
            if name in node_repl:
                opts = get_opts(node)
                if isinstance(opts, dict):
                    t = opts.get("text", "")
                    if isinstance(t, str) and t:
                        opts["text"] = node_repl[name]
                        ans += 1
            for c in get_children(node):
                ans += node_pass(c)
            return ans

        changed += node_pass(inner)

        if changed:
            new_plain = json.dumps(doc, ensure_ascii=False).encode("utf-8")
            # preserve original formatting quirks? re-encode as json text
            new_blob = header + rc4(key, zlib.compress(new_plain))
            entry_map[n] = new_blob
            patched_count += 1
            total_changed += changed
            print(f"patched {csb_name or n[:20]}: {changed} nodes")

    print(f"total files: {patched_count}, nodes: {total_changed}")

    if "--check" in sys.argv:
        return

    if os.path.exists(APK_DST):
        os.remove(APK_DST)
    zo = zipfile.ZipFile(APK_DST, "w")
    for info in zf.infolist():
        if info.filename in entry_map:
            zo.writestr(info, entry_map[info.filename], compress_type=info.compress_type)
            continue
        if info.filename.startswith("META-INF/"):
            continue
        zo.writestr(info, zf.read(info.filename), compress_type=info.compress_type)
    zo.close()
    zf.close()
    print("wrote", APK_DST, os.path.getsize(APK_DST))


if __name__ == "__main__":
    main()
