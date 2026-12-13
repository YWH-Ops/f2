"""扫描所有解密后的 UI json，找含建角/选服/进入游戏关键控件的界面。"""
import glob
import json
import os

KEYS = ("createRoleName", "editBoxName", "CreateRole", "btnCreate",
        "btnEnter", "btnRandom", "roleName", "RoleName")

for f in glob.glob("_peek/decrypted/**/*.json", recursive=True):
    try:
        d = json.load(open(f, encoding="utf-8"))
    except Exception:
        continue
    if not isinstance(d, dict):
        continue
    name = d.get("Name") or ""
    s = json.dumps(d, ensure_ascii=False)
    hits = [k for k in KEYS if k in s]
    if hits or any(k in name for k in ("Create", "Role", "SelectServer")):
        print(f"{os.path.basename(f)} | top={name} | hits={hits}")
