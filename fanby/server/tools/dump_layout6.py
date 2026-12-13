"""打印底栏布局中关键节点的锚点与边距（判断坐标系）。"""
import json
import sys

d = json.load(open(r"e:\f2\fanby\_peek\decrypted\986b02d835ef\5V4u259X609026500Y78E870476m9m60x99P17467592.json", encoding="utf-8"))
root = d["Content"]["Content"]["ObjectData"]


def walk(node):
    name = node.get("Name", "")
    if name in ("Layer", "panelBtm", "panel_coord", "container_remindList", "btn_quest", "btn_summon", "lbl_quest", "lbl_summon", "lbl_x_num", "lbl_y_num", "btn_unfold", "btn_cityList_switch"):
        print("%-24s ctype=%-18s pos=%s,%s size=%s,%s anchor=%s margins(LR/TB)=%s/%s"
              % (name, node.get("ctype"), node.get("Position", {}).get("X"), node.get("Position", {}).get("Y"),
                 node.get("Size", {}).get("X"), node.get("Size", {}).get("Y"),
                 node.get("AnchorPoint"), (node.get("LeftMargin"), node.get("RightMargin")),
                 (node.get("TopMargin"), node.get("BottomMargin"))))
    for ch in node.get("Children", []) or []:
        walk(ch)


walk(root)
