"""解析 DB_guide_new.js 的 .dis，输出每一步引导的字段（值在 initprop 之前）。"""
import re
import sys

path = sys.argv[1]
prog_key = re.compile(r"^[0-9A-F]+\s+(.*)$")
initprop = re.compile(r'^initprop\s+"([^"]+)"$')
value_re = re.compile(
    r'^(uint16\s+\d+|int8\s+-?\d+|zero|one|true|false|string\s+"([^"]*)"|'
    r'floatbit|negative|uint8\s+\d+)')


def norm(op):
    m = re.match(r'^(uint16|int8|uint8)\s+(-?\d+)$', op)
    if m:
        return m.group(2)
    m = re.match(r'^string\s+"(.*)"$', op)
    if m:
        return m.group(1)
    return op


entries = []
cur = None
pending = None

for line in open(path, encoding="utf-8", errors="replace"):
    m = prog_key.match(line.strip())
    if not m:
        continue
    op = m.group(1).strip()

    if op in ("newinit 1", "initelem", "leavewith", "endinit"):
        if op == "endinit":
            if cur:
                entries.append(cur)
                cur = None
        continue

    pm = initprop.match(op)
    if pm:
        if cur is None:
            cur = {}
        cur[pm.group(1)] = norm(pending) if pending is not None else None
        pending = None
        continue

    if value_re.match(op):
        pending = op

for e in entries:
    gid = str(e.get("guide_id", "?"))
    if not gid.isdigit() or int(gid) < 1000:
        continue
    print("%s | ui=%-46s | waitui=%-22s | finger=%s | bg=%s dlg=%s | "
          "tips=%s | next=%s | mask=%s | refs=%s" % (
              gid,
              e.get("ui_id_name") or "",
              e.get("wait_ui_load") or "",
              e.get("ui_finger_type"),
              e.get("bg_state"), e.get("dialog_id"),
              e.get("tips_content") or "",
              e.get("next_guide_id"),
              e.get("ui_mask_pos") or "",
              e.get("ui_mask_reference") or "",
          ))
