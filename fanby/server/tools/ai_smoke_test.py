#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""AI 玩家冒烟测试（只读检查运行中的区服）。

用法：
  python tools/ai_smoke_test.py [--dir data] [--admin http://127.0.0.1:8091]
                                [--user admin --password ...]

检查项（任一失败返回 1）：
  1. data/ai_plan.txt 存在且 enabled=1
  2. characters.txt 里 ai_ 账号数 >= 计划数量（受每州上限影响）
  3. 至少一个 AI 公会（leader uid >= 200000）
  4. 至少一个 AI 公会发布了 [AI指令]（公告或 union_chat）
  5. 若 npc_city_state.txt 存在，至少一座城被公会占领
  6. 后台 /api/ai/list 能返回 ai 列表（提供账号密码时）
"""
import argparse
import json
import os
import sys
import urllib.request


def read(path):
    try:
        with open(path, "r", encoding="utf-8") as f:
            return f.read()
    except OSError:
        return ""


def check(cond, msg, fails):
    print(("PASS " if cond else "FAIL ") + msg)
    if not cond:
        fails.append(msg)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default=os.path.join(os.path.dirname(__file__), "..", "data"))
    ap.add_argument("--admin", default="http://127.0.0.1:8091")
    ap.add_argument("--server", type=int, default=0)
    ap.add_argument("--user", default="")
    ap.add_argument("--password", default="")
    args = ap.parse_args()
    d = os.path.abspath(args.dir)
    fails = []

    plan = read(os.path.join(d, "ai_plan.txt"))
    cfg = {}
    for line in plan.splitlines():
        line = line.split("#")[0].strip()
        if "=" in line:
            k, v = line.split("=", 1)
            cfg[k.strip()] = v.strip()
    want = int(cfg.get("count", "0") or 0)
    check(plan != "", "ai_plan.txt 存在", fails)
    check(cfg.get("enabled") == "1", "ai_plan enabled=1", fails)

    chars = read(os.path.join(d, "characters.txt"))
    ai_rows = [l for l in chars.splitlines() if l.startswith("ai_")]
    cap = int(cfg.get("max_ai_per_region", "10") or 10) * max(
        1, len(cfg.get("regions", "1").split(","))
    )
    check(len(ai_rows) >= min(want, cap), f"AI 账号 {len(ai_rows)} >= min(计划 {want}, 上限 {cap})", fails)
    check(all(len(l.split("\t")) >= 11 for l in ai_rows), "AI 存档行列数完整", fails)

    guilds = read(os.path.join(d, "guilds.txt"))
    ai_guilds = []
    for line in guilds.splitlines():
        if not line or line.startswith("#"):
            continue
        f = line.split("\t")
        if len(f) >= 13 and f[2].isdigit() and int(f[2]) >= 200000:
            ai_guilds.append(f)
    check(bool(ai_guilds), f"存在 AI 当会长的公会 {len(ai_guilds)} 个", fails)

    chat = read(os.path.join(d, "union_chat.txt"))
    check("[AI指令]" in chat or any("[AI指令]" in g[6] for g in ai_guilds), "AI 发布过 [AI指令]", fails)

    city = read(os.path.join(d, "npc_city_state.txt"))
    owned = [
        l for l in city.splitlines()
        if l and not l.startswith("#") and len(l.split("\t")) >= 2 and l.split("\t")[1] not in ("", "0")
    ]
    if city:
        check(bool(owned), f"NPC 城池被占领 {len(owned)} 座", fails)

    if args.user and args.password:
        try:
            body = json.dumps({"username": args.user, "password": args.password}).encode()
            req = urllib.request.Request(
                args.admin + "/api/login",
                data=body,
                headers={"Content-Type": "application/json"},
            )
            token = json.loads(urllib.request.urlopen(req, timeout=5).read())["token"]
            sid = args.server or 1
            req = urllib.request.Request(
                f"{args.admin}/api/ai/list?server={sid}",
                headers={"Authorization": "Bearer " + token},
            )
            data = json.loads(urllib.request.urlopen(req, timeout=5).read())
            check(data.get("ok") and isinstance(data.get("ai"), list), "后台 /api/ai/list 正常", fails)
        except Exception as e:  # noqa: BLE001
            check(False, f"后台 API 调用失败: {e}", fails)

    print(("ALL PASS" if not fails else f"{len(fails)} FAILED"))
    return 0 if not fails else 1


if __name__ == "__main__":
    sys.exit(main())
