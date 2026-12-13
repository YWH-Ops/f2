class_name Res
extends RefCounted
## 资源 / 奖励解析小工具。
##
## 表里只存资源 id（task.rewards = "5,3000;11,2500;1,1500;"），没有名字表，
## 这里按已知 id 给名字，未知 id 原样显示成「道具{id}」，不编造。

const NAMES := {1: "木", 2: "石", 3: "铁", 4: "粮", 5: "金", 11: "元"}
const COLORS := {
	1: Color("#6fdb8f"), 2: Color("#a8b4cc"), 3: Color("#8fb8ff"),
	4: Color("#f0c46b"), 5: Color("#f0c46b"), 11: Color("#59d3f0"),
}


static func label(id: int) -> String:
	return NAMES.get(id, "道具%d" % id)


static func color(id: int) -> Color:
	return COLORS.get(id, Color("#6b7893"))


static func is_known(id: int) -> bool:
	return NAMES.has(id)


## "1,1500;3,800;" -> [[1, 1500], [3, 800]]
static func parse_pairs(s: String) -> Array:
	var out := []
	for seg in s.split(";", false):
		var parts := seg.split(",")
		if parts.size() < 2:
			continue
		out.append([int(parts[0]), int(parts[1])])
	return out


## 12345 -> "12,345"
static func fmt(n: int) -> String:
	var s := str(absi(n))
	var out := ""
	var c := 0
	for i in range(s.length() - 1, -1, -1):
		out = s[i] + out
		c += 1
		if c % 3 == 0 and i > 0:
			out = "," + out
	return ("-" if n < 0 else "") + out


## 一条奖励的紧凑 chip：徽标 + ×数量
static func reward_chip(id: int, amount: int) -> Control:
	var row := Kit.hbox(4)
	row.add_child(Kit.badge(label(id).substr(0, 1), color(id), 20, 11))
	row.add_child(Kit.lbl("×%s" % fmt(amount), 13, Kit.TXT_2))
	return row
