class_name BattleReportScreen
extends Control
## 真实战报列表与详情。所有数据来自 cmd10/cmd11 的 PB 回包。

var _list: VBoxContainer
var _status: Label
var _detail_title: Label
var _detail_meta: Label
var _detail_stats: Label
var _detail_atoms: Label
var _detail_loading: Label
var _detail_scroll: ScrollContainer
var _selected_id := 0


func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.62)
	dim.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	dim.gui_input.connect(func(e):
		if e is InputEventMouseButton and e.pressed:
			UIRouter.back())
	add_child(dim)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	var m := Layout.s(48)
	margin.offset_left = Layout.content_left() + m
	margin.offset_right = Layout.content_left() + Layout.content_width() - m - Layout.viewport_size.x
	margin.offset_top = Layout.safe_top + Layout.s(70)
	margin.offset_bottom = -Layout.safe_bottom - Layout.s(70)
	add_child(margin)
	var card := OriginalTheme.panel(Color(0.055, 0.05, 0.043, 0.99))
	margin.add_child(card)
	var root := OriginalTheme.vbox(14)
	card.add_child(root)
	var header := OriginalTheme.hbox(14)
	root.add_child(header)
	header.add_child(OriginalTheme.label("战报", 32, OriginalTheme.GOLD))
	_status = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	_status.size_flags_horizontal = SIZE_EXPAND_FILL
	header.add_child(_status)
	var refresh := OriginalTheme.button("刷新", 19, false)
	refresh.custom_minimum_size.x = Layout.s(96)
	refresh.pressed.connect(_request_list)
	header.add_child(refresh)
	var close := OriginalTheme.button("关闭", 20, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	header.add_child(close)
	var content := HBoxContainer.new()
	content.add_theme_constant_override("separation", Layout.s(18))
	content.size_flags_vertical = SIZE_EXPAND_FILL
	root.add_child(content)
	var list_scroll := ScrollContainer.new()
	list_scroll.custom_minimum_size.x = 0
	list_scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	list_scroll.size_flags_stretch_ratio = 1.15
	list_scroll.size_flags_vertical = SIZE_EXPAND_FILL
	list_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	content.add_child(list_scroll)
	_list = OriginalTheme.vbox(9)
	_list.size_flags_horizontal = SIZE_EXPAND_FILL
	list_scroll.add_child(_list)
	_build_detail(content)
	BattleReports.reports_changed.connect(_reload_list)
	BattleReports.detail_changed.connect(_on_detail)
	_reload_list()
	_request_list()


func _build_detail(parent: HBoxContainer) -> void:
	var panel := OriginalTheme.panel(Color(0.09, 0.078, 0.06, 1))
	panel.custom_minimum_size.x = 0
	panel.size_flags_horizontal = SIZE_EXPAND_FILL
	panel.size_flags_stretch_ratio = 1.0
	panel.size_flags_vertical = SIZE_EXPAND_FILL
	parent.add_child(panel)
	var box := OriginalTheme.vbox(12)
	panel.add_child(box)
	_detail_title = OriginalTheme.label("选择战报", 27, OriginalTheme.GOLD)
	_detail_title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_title.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_title)
	_detail_meta = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	_detail_meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_meta)
	_detail_scroll = ScrollContainer.new()
	_detail_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_detail_scroll.size_flags_vertical = SIZE_EXPAND_FILL
	_detail_scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	box.add_child(_detail_scroll)
	var body := OriginalTheme.vbox(12)
	body.size_flags_horizontal = SIZE_EXPAND_FILL
	_detail_scroll.add_child(body)
	_detail_stats = OriginalTheme.label("", 19, OriginalTheme.TEXT)
	_detail_stats.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_stats.size_flags_horizontal = SIZE_EXPAND_FILL
	body.add_child(_detail_stats)
	_detail_loading = OriginalTheme.label("", 18, OriginalTheme.GOLD)
	body.add_child(_detail_loading)
	_detail_atoms = OriginalTheme.label("", 17, OriginalTheme.TEXT_DIM)
	_detail_atoms.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_atoms.size_flags_horizontal = SIZE_EXPAND_FILL
	body.add_child(_detail_atoms)


func _request_list() -> void:
	if BattleReports.request_list() != OK:
		_status.text = BattleReports.last_error
	else:
		_status.text = "正在读取真实战报…"


func _reload_list() -> void:
	if not is_instance_valid(_list):
		return
	for c in _list.get_children():
		c.queue_free()
	_status.text = BattleReports.last_error if not BattleReports.last_error.is_empty() else ("%d 封战报" % BattleReports.reports.size())
	if BattleReports.reports.is_empty():
		var empty_text := "暂无战斗记录。\n出征并产生战斗后，可点击刷新读取服务端战报。"
		if not BattleReports.last_error.is_empty():
			empty_text = BattleReports.last_error
		var empty := OriginalTheme.label(empty_text, 20, OriginalTheme.TEXT_DIM)
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_list.add_child(empty)
		return
	for report in BattleReports.reports:
		var id := int(report["battle_id"])
		var won := bool(report["won"])
		var title := "%s  #%d" % ["战斗胜利" if won else "战斗未获胜", id]
		var place := String(report["place"])
		if place.is_empty():
			var wid := int(report["wid"])
			place = "%d,%d" % [wid / 10000, wid % 10000] if wid > 0 else "未知地块"
		var text := "%s\n%s  ·  攻方兵力 %s / 守军 %s" % [
			title, place, _num(report["attack_hp"]), _num(report["defend_hp"]),
		]
		var button := OriginalTheme.button(text, 18, id == _selected_id)
		button.custom_minimum_size.y = Layout.s(86)
		button.clip_text = false
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		button.pressed.connect(func(): _select(report))
		_list.add_child(button)


func _select(report: Dictionary) -> void:
	_selected_id = int(report["battle_id"])
	_render_summary(report)
	_reload_list()
	if BattleReports.details.has(_selected_id):
		_render_detail(BattleReports.details[_selected_id])
	else:
		_detail_loading.text = "正在读取战报详情…"
		_detail_atoms.text = ""
		BattleReports.request_detail(_selected_id)


func _render_summary(r: Dictionary) -> void:
	var result := "胜利" if bool(r["won"]) else "未获胜"
	_detail_title.text = "%s · %s" % [result, r["place"] if not String(r["place"]).is_empty() else "战报 #%d" % int(r["battle_id"])]
	var wid := int(r["wid"])
	_detail_meta.text = "战报 #%d  %s\n坐标 %d,%d  ·  %s\n%s vs %s" % [
		int(r["battle_id"]), BattleReports.format_time(int(r["time"])),
		wid / 10000, wid % 10000,
		"NPC 守军" if int(r["npc"]) != 0 else "玩家/守军",
		String(r["attacker"]), String(r["defender"]),
	]
	var attack_name := BattleReports.hero_name(int(r["attack_hero"]))
	var defend_name := BattleReports.hero_name(int(r["defend_hero"]))
	_detail_stats.text = "攻方：%s（Lv.%d），战前兵力 %s\n守方：%s（Lv.%d），战前兵力 %s\n\n" % [
		attack_name, int(r["attack_level"]), _num(r["attack_hp"]),
		defend_name, int(r["defend_level"]), _num(r["defend_hp"]),
	]


func _on_detail(battle_id: int) -> void:
	if battle_id == _selected_id:
		_render_detail(BattleReports.details[battle_id])


func _render_detail(detail: Dictionary) -> void:
	_detail_loading.text = ""
	var lines := PackedStringArray()
	lines.append("逐阵位战后统计（同一槽位多场攻城战斗显示最后一场）：")
	for slot in detail["slots"]:
		var hero := BattleReports.hero_name(int(slot["hero_id"]))
		lines.append("%s 阵位 %d｜%s Lv.%d\n  兵力 %s → %s；本场损失 %s，累计伤兵 %s" % [
			String(slot["side"]), int(slot["slot"]) % 3 if int(slot["slot"]) > 3 else int(slot["slot"]),
			hero, int(slot["level"]), _num(slot["before"]), _num(slot["after"]),
			_num(slot["lost"]), _num(slot["wounded"]),
		])
	if lines.size() == 1:
		lines.append("服务端未提供可解析的逐卡战斗原子；列表结果仍为真实结果。")
	_detail_atoms.text = "\n\n".join(lines)


func _num(v: Variant) -> String:
	var n := int(v)
	var s := str(absi(n))
	var out := ""
	while s.length() > 3:
		out = "," + s.right(3) + out
		s = s.left(s.length() - 3)
	return ("-" if n < 0 else "") + s + out


func _exit_tree() -> void:
	if BattleReports.reports_changed.is_connected(_reload_list):
		BattleReports.reports_changed.disconnect(_reload_list)
	if BattleReports.detail_changed.is_connected(_on_detail):
		BattleReports.detail_changed.disconnect(_on_detail)
