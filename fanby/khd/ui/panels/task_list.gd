extends Control
## 任务面板（数据驱动）：左侧任务类型，右侧任务列表（标题/描述/条件/奖励/前往）。
## 数据源 data/tables/task.tbl + language_cn；类型名按 task_type 推（1 主线 / 2 支线 / 3 日常）。

const TYPE_NAME := {1: "主线", 2: "支线", 3: "日常", 4: "活动", 5: "成就"}
const TYPE_COLOR := {
	1: Color("#f0c46b"), 2: Color("#8fb8ff"), 3: Color("#6fdb8f"),
	4: Color("#a98bff"), 5: Color("#59d3f0"),
}

var _rows: Array = []
var _type := 0
var _shell: PanelShell
var _list: VBoxContainer


func _ready() -> void:
	_rows = Tables.all("task")
	_shell = PanelShell.create("任务", "任务表 %d 条 · 按优先级排序" % _rows.size(), 1560, 860)
	_shell.with_close_button()
	add_child(_shell)

	var split := Kit.hbox(16)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_shell.body.add_child(split)
	split.add_child(_side())
	split.add_child(_right())

	_shell.foot.add_child(Kit.lbl("奖励与条件文案均取自 task / language_cn 表", 13, Kit.TXT_3))
	_shell.foot.add_child(Kit.ghost("一键前往", 130, 44))
	_shell.foot.add_child(Kit.primary("全部领取", 150, 44))


func _side() -> Control:
	var c := Kit.card(Kit.SURF_LO, 14, 12, Kit.STROKE, 0.2)
	c.custom_minimum_size = Vector2(250, 0)
	var v := Kit.vbox(8)
	Kit.card_body(c).add_child(v)
	v.add_child(Kit.lbl("任务分类", 14, Kit.TXT_3))
	v.add_child(_cat(0, "全部任务", _rows.size()))
	for t in [1, 2, 3, 4, 5]:
		var n := 0
		for r in _rows:
			if int(float(r.get("task_type", 0))) == t:
				n += 1
		if n == 0:
			continue
		v.add_child(_cat(t, TYPE_NAME.get(t, "类型%d" % t), n))
	return c


func _cat(t: int, name: String, count: int) -> Control:
	var active := _type == t
	var p := PanelContainer.new()
	var bg := Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.14) if active else Color(0, 0, 0, 0)
	p.add_theme_stylebox_override("panel", Kit.sb(bg, 10, Color(0, 0, 0, 0), 0))
	var m := MarginContainer.new()
	for side in ["margin_left", "margin_right"]:
		m.add_theme_constant_override(side, 10)
	m.add_theme_constant_override("margin_top", 6)
	m.add_theme_constant_override("margin_bottom", 6)
	p.add_child(m)
	var row := Kit.hbox(8)
	m.add_child(row)
	var col: Color = TYPE_COLOR.get(t, Kit.TXT_2)
	row.add_child(Kit.badge(name.substr(0, 1), col, 24, 12))
	row.add_child(Kit.lbl(name, 16, Kit.GOLD if active else Kit.TXT))
	row.add_child(Kit.spacer())
	row.add_child(Kit.lbl(str(count), 14, Kit.TXT_3))
	return p


func _right() -> Control:
	var v := Kit.vbox(10)
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.size_flags_vertical = Control.SIZE_EXPAND_FILL

	var head := Kit.hbox(10)
	v.add_child(head)
	head.add_child(Kit.lbl("排序", 14, Kit.TXT_3))
	head.add_child(_pill("优先级 ↓", true))
	head.add_child(_pill("最新发布", false))
	head.add_child(Kit.spacer())
	head.add_child(Kit.lbl("显示前 12 条 / 共 %d 条" % _rows.size(), 13, Kit.TXT_3))

	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	v.add_child(scroll)
	_list = Kit.vbox(10)
	_list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(_list)

	var picked := []
	for r in _rows:
		if _type == 0 or int(float(r.get("task_type", 0))) == _type:
			picked.append(r)
	picked.sort_custom(func(a, b):
		var pa := int(float(a.get("priority", 99)))
		var pb := int(float(b.get("priority", 99)))
		if pa == pb:
			return int(float(a.get("task_id", 0))) < int(float(b.get("task_id", 0)))
		return pa < pb)
	for i in mini(12, picked.size()):
		_list.add_child(_task_row(picked[i], i + 1))
	return v


func _pill(text: String, active: bool) -> Control:
	var p := PanelContainer.new()
	p.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	var bg := Color(Kit.GOLD.r, Kit.GOLD.g, Kit.GOLD.b, 0.14) if active else Color(1, 1, 1, 0.05)
	p.add_theme_stylebox_override("panel", Kit.sb(bg, 16, Color(0, 0, 0, 0), 0))
	var l := Kit.lbl(text, 13, Kit.GOLD if active else Kit.TXT_2, HORIZONTAL_ALIGNMENT_CENTER)
	l.custom_minimum_size = Vector2(104, 32)
	p.add_child(l)
	return p


func _task_row(r: Dictionary, idx: int) -> Control:
	var t := int(float(r.get("task_type", 0)))
	var col: Color = TYPE_COLOR.get(t, Kit.TXT_2)
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel",
		Kit.sb(Color(Kit.SURF.r, Kit.SURF.g, Kit.SURF.b, 0.92), 12, Kit.STROKE, 1, 0.18))
	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", 12)
	m.add_theme_constant_override("margin_right", 12)
	m.add_theme_constant_override("margin_top", 10)
	m.add_theme_constant_override("margin_bottom", 10)
	p.add_child(m)
	var row := Kit.hbox(12)
	m.add_child(row)

	row.add_child(Kit.badge(TYPE_NAME.get(t, "任").substr(0, 1), col, 40, 17))

	var txt := Kit.vbox(2)
	txt.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(txt)
	txt.add_child(_clip(Lang.t(String(r.get("task_name", ""))), 17, Kit.TXT))
	txt.add_child(_clip(Lang.t(String(r.get("description", ""))), 12, Kit.TXT_3))

	var cond := Kit.vbox(2)
	cond.custom_minimum_size = Vector2(200, 0)
	row.add_child(cond)
	cond.add_child(Kit.lbl("条件", 11, Kit.TXT_3))
	cond.add_child(_clip(Lang.t(String(r.get("condition_name", ""))), 13, Kit.TXT_2))

	var rew := Kit.hbox(8)
	rew.custom_minimum_size = Vector2(300, 0)
	row.add_child(rew)
	var pairs := Res.parse_pairs(String(r.get("rewards", "")))
	for i in mini(4, pairs.size()):
		rew.add_child(Res.reward_chip(pairs[i][0], pairs[i][1]))
	if pairs.size() > 4:
		rew.add_child(Kit.lbl("+%d" % (pairs.size() - 4), 12, Kit.TXT_3))

	row.add_child(Kit.primary("前往", 92, 40))
	return p


## 单行省略标签：不撑宽、超长裁切，长文案不会把整行顶出面板
func _clip(text: String, size: int, col: Color) -> Label:
	var l := Kit.lbl(text.replace("\\n", " "), size, col)
	l.clip_text = true
	l.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	l.custom_minimum_size = Vector2(0, 0)
	l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return l


func _list_clear() -> void:
	for c in _list.get_children():
		c.queue_free()
