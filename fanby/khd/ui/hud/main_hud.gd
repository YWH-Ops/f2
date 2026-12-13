extends Control
## 主城 HUD —— 按 E:\zq\game_project\frontend_web 的设计稿重做
##
## 设计对应关系（web → 这里）：
##   #avatar-btn 60px 圆形、2px 金边              → 左上头像
##   战力 / 领土 金边小牌                          → 头像右侧两枚标签
##   #task-list-panel（top:80 left:10 w:220）      → 左「当前任务」卡
##   #resources-panel（顶部居中黑 60% 胶囊 h36）    → 四资源条（+产出 / 存量）
##   #top-right-currency（金币/银币/铜钱）          → 右上货币条
##   #top-right-hud（金框方钮 地图 / 标记）         → 右上两钮
##   #tile-info-panel（rgba(38,33,84,.7) 1px #7f8c8d） → 左「地块信息」卡（选中后出现）
##   #chat-preview-bubble(400×50) + 好友/邮件圆钮   → 左下聊天预览
##   #bottom-left-menu 黄色按钮（武将/技能/联盟…）   → 底部左侧黄钮排
##   #bottom-right-menu → 招募大图钮                → 右下招募
##
## 坐标统一 S=1.4 放大（web 是按 1366 宽的浏览器写的，1080p 下放大后观感一致）。

const S := 1.4
var _city := Vector2i.ZERO
var _city_name := "主城"

var _map
var _task_card: PanelContainer
var _task_list: VBoxContainer
var _info_card: PanelContainer
var _info_head: Label
var _info_rows: VBoxContainer
var _res: Dictionary = {}
var _tags: Dictionary = {}
var _tick_acc := 9.0
var _toast_lbl: Label = null
var _opened: Dictionary = {}
var _marks: Array[Vector2i] = []


func _ready() -> void:
	_build_map()
	_city = _map.capital()
	_city_name = _map.capital_name()
	_map.assault_done.connect(_on_assault)
	_build_avatar_cluster()
	_build_resource_bar()
	_build_currency()
	_build_top_right()
	_build_task_card()
	_build_info_card()
	_build_chat_preview()
	_build_bottom_menu()
	_build_recruit()
	_build_camera_buttons()
	# 截图自检：--selftest 时自动选中主城旁一块地，验证地块信息卡
	if OS.get_cmdline_user_args().has("--selftest"):
		await get_tree().process_frame
		await get_tree().process_frame
		_map.selected = _city + Vector2i(3, 2)
		_on_tile_picked(_city + Vector2i(3, 2))


func f(v: float) -> float:
	return v * S


# ================================================================ 地图
func _build_map() -> void:
	var m = Control.new()
	m.name = "IsoMap"
	m.set_script(load("res://ui/map/iso_map.gd"))
	m.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(m)
	m.tile_picked.connect(_on_tile_picked)
	_map = m


func _on_tile_picked(cell: Vector2i) -> void:
	if not _marks.has(cell):
		_marks.append(cell)
		if _marks.size() > 30:
			_marks.pop_front()
	_show_tile_info(cell)


# ================================================================ 左上头像 / 战力 / 领土
func _build_avatar_cluster() -> void:
	var av := PanelContainer.new()
	av.position = Vector2(f(12), f(10))
	av.size = Vector2(f(60), f(60))
	av.add_theme_stylebox_override("panel", Kit.sb(Kit.SURF, int(f(30)), Kit.GOLD, 2, 0.5))
	av.tooltip_text = "指挥官 · 火麒麟"
	av.add_child(_lbl("火", 26, Kit.GOLD, HORIZONTAL_ALIGNMENT_CENTER))
	add_child(av)

	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", int(f(4)))
	col.position = Vector2(f(12) + f(60) + f(10), f(10))
	add_child(col)
	col.add_child(_tag("战力", "0", "power"))
	col.add_child(_tag("领土", "0", "land"))


func _tag(key: String, value: String, id := "") -> PanelContainer:
	var p := PanelContainer.new()
	p.add_theme_stylebox_override("panel", Kit.sb(Color(Kit.SURF.r, Kit.SURF.g, Kit.SURF.b, 0.9), 5, Kit.GOLD, 1, 0.3))
	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", int(f(8)))
	m.add_theme_constant_override("margin_right", int(f(8)))
	m.add_theme_constant_override("margin_top", int(f(1)))
	m.add_theme_constant_override("margin_bottom", int(f(1)))
	p.add_child(m)
	var row := Kit.hbox(int(f(5)))
	m.add_child(row)
	row.add_child(_lbl(key, f(12), Kit.GOLD, HORIZONTAL_ALIGNMENT_LEFT))
	var v := _lbl(value, f(13), Kit.GOLD)
	row.add_child(v)
	v.add_theme_color_override("font_color", Kit.GOLD)
	if not id.is_empty():
		_tags[id] = v
	return p


## 每秒把地图状态推到 HUD（资源产出/存量、战力、领土、部队）
func _process(delta: float) -> void:
	_tick_acc += delta
	if _tick_acc < 0.25:
		return
	_tick_acc = 0.0
	_refresh_state()


func _refresh_state() -> void:
	var st: Dictionary = _map.state()
	var rate: Dictionary = st["rate"]
	var stock: Dictionary = st["stock"]
	for ch in _res.keys():
		var entry: Dictionary = _res[ch]
		var r: int = int(round(float(rate[ch])))
		(entry["yield"] as Label).text = "+%d/秒" % r
		(entry["amount"] as Label).text = _num(int(float(stock[ch])))
	if _tags.has("power"):
		(_tags["power"] as Label).text = _num(int(st["power"]))
	if _tags.has("land"):
		(_tags["land"] as Label).text = "%d/%d" % [int(st["owned"]), int(st["total"])]




func _on_assault(ok: bool, text: String) -> void:
	_toast(text, Kit.GREEN if ok else Kit.RED)
	if _info_card.visible and _map.selected.x >= 0:
		_show_tile_info(_map.selected)


func _toast(text: String, col: Color) -> void:
	if _toast_lbl == null:
		_toast_lbl = _lbl("", f(14), col, HORIZONTAL_ALIGNMENT_CENTER)
		_toast_lbl.anchor_left = 0.5
		_toast_lbl.anchor_right = 0.5
		_toast_lbl.anchor_top = 1.0
		_toast_lbl.anchor_bottom = 1.0
		_toast_lbl.offset_left = -f(230)
		_toast_lbl.offset_right = f(230)
		_toast_lbl.offset_top = -f(140)
		_toast_lbl.offset_bottom = -f(140) + f(30)
		_toast_lbl.add_theme_stylebox_override("normal", Kit.sb(Color(0, 0, 0, 0.78), 6, col, 1))
		add_child(_toast_lbl)
	_toast_lbl.text = text
	_toast_lbl.add_theme_color_override("font_color", col)
	_toast_lbl.visible = true
	await get_tree().create_timer(3.2).timeout
	if is_instance_valid(_toast_lbl):
		_toast_lbl.visible = false


# ================================================================ 顶部居中资源条
func _build_resource_bar() -> void:
	var bar := Kit.pill(0.6, int(f(10)), f(36))
	bar.anchor_left = 0.5
	bar.anchor_right = 0.5
	bar.offset_left = -f(252)
	bar.offset_right = f(252)
	bar.offset_top = f(6)
	bar.offset_bottom = f(6) + f(36)
	add_child(bar)

	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", int(f(18)))
	m.add_theme_constant_override("margin_right", int(f(18)))
	bar.add_child(m)
	var row := Kit.hbox(int(f(16)))
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	m.add_child(row)

	var specs := [
		["粮", Kit.GOLD, "+2,040", "9,100"],
		["木", Kit.GREEN, "+1,560", "8,000"],
		["石", Kit.TXT_2, "+1,200", "6,200"],
		["铁", Kit.CYAN, "+980", "4,800"],
	]
	for sp in specs:
		row.add_child(_res_item(sp[0], sp[1], sp[2], sp[3]))


func _res_item(ch: String, col: Color, yield_text: String, amount_text: String) -> Control:
	var h := Kit.hbox(int(f(6)))
	var badge := PanelContainer.new()
	badge.custom_minimum_size = Vector2(f(32), f(32))
	badge.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	badge.add_theme_stylebox_override("panel",
		Kit.sb(Color(col.r, col.g, col.b, 0.16), int(f(8)), Color(col.r, col.g, col.b, 0.55), 1))
	badge.add_child(_lbl(ch, f(17), col, HORIZONTAL_ALIGNMENT_CENTER))
	h.add_child(badge)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 0)
	v.alignment = BoxContainer.ALIGNMENT_CENTER
	h.add_child(v)
	var y := _lbl(yield_text, f(11), Kit.GREEN)
	var a := _lbl(amount_text, f(11), Kit.TXT)
	v.add_child(y)
	v.add_child(a)
	_res[ch] = {"yield": y, "amount": a}
	return h


# ================================================================ 右上货币
func _build_currency() -> void:
	var bar := Kit.pill(0.6, int(f(10)), f(36))
	bar.anchor_left = 1.0
	bar.anchor_right = 1.0
	bar.offset_left = -f(214)
	bar.offset_right = -f(12)
	bar.offset_top = f(6)
	bar.offset_bottom = f(6) + f(36)
	add_child(bar)

	var m := MarginContainer.new()
	m.add_theme_constant_override("margin_left", int(f(14)))
	m.add_theme_constant_override("margin_right", int(f(14)))
	bar.add_child(m)
	var row := Kit.hbox(int(f(12)))
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	m.add_child(row)
	for sp in [["金", Kit.GOLD, "50,000"], ["银", Kit.TXT_2, "9,420"], ["铜", Kit.GOLD_D, "168,300"]]:
		var g := Kit.hbox(int(f(4)))
		g.add_child(_lbl(sp[0], f(12), sp[1]))
		g.add_child(_lbl(sp[2], f(13), sp[1]))
		row.add_child(g)


# ================================================================ 右上功能钮（地图 / 标记）
func _build_top_right() -> void:
	var row := Kit.hbox(int(f(8)))
	row.anchor_left = 1.0
	row.anchor_right = 1.0
	row.offset_left = -f(12) - f(52) * 2 - f(8)
	row.offset_right = -f(12)
	row.offset_top = f(48)
	row.offset_bottom = f(48) + f(32)
	add_child(row)

	var b_map := Kit.board_btn("地图", f(52), f(32), f(13))
	b_map.tooltip_text = "世界地图"
	b_map.pressed.connect(_open_world_map)
	row.add_child(b_map)

	var b_mark := Kit.board_btn("标记", f(52), f(32), f(13))
	b_mark.tooltip_text = "已标记坐标"
	b_mark.pressed.connect(_open_marks)
	row.add_child(b_mark)


# ================================================================ 左侧任务卡
func _build_task_card() -> void:
	_task_card = Kit.card(Color(Kit.SURF.r, Kit.SURF.g, Kit.SURF.b, 0.8), 5, f(10), Kit.LINE, 0.3)
	_task_card.position = Vector2(f(10), f(80))
	_task_card.custom_minimum_size = Vector2(f(220), 0)
	_task_card.size = Vector2(f(220), f(150))
	_task_card.gui_input.connect(_on_task_card_input)
	add_child(_task_card)

	var v := Kit.vbox(int(f(5)))
	Kit.card_body(_task_card).add_child(v)

	var head := _lbl("当前任务", f(13), Kit.GOLD)
	head.add_theme_color_override("font_color", Kit.GOLD)
	v.add_child(head)
	v.add_child(Kit.hairline(0.9))

	_task_list = Kit.vbox(int(f(4)))
	v.add_child(_task_list)
	_fill_tasks()


func _fill_tasks() -> void:
	var rows: Array = Tables.all("task")
	var shown := 0
	for r in rows:
		if shown >= 4:
			break
		if not (r is Dictionary):
			continue
		var nm := Lang.t(String(r.get("task_name", "")))
		if nm.is_empty() or nm.begins_with("QuestTitel"):
			continue
		var line := Kit.hbox(int(f(4)))
		var dot := _lbl("·", f(12), Kit.GREEN)
		line.add_child(dot)
		var t := _lbl(nm, f(11), Kit.TXT)
		t.clip_text = true
		t.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		line.add_child(t)
		line.add_child(_lbl("0/1", f(11), Kit.TXT_3))
		_task_list.add_child(line)
		shown += 1

	if shown == 0:
		_task_list.add_child(_lbl("暂无任务", f(11), Kit.TXT_3))
	else:
		var more := _lbl("查看全部 %d 条 ›" % rows.size(), f(10), Kit.TXT_3)
		_task_list.add_child(more)


func _on_task_card_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		var mb := e as InputEventMouseButton
		if mb.pressed and mb.button_index == MOUSE_BUTTON_LEFT:
			_open_panel("res://ui/panels/TaskList.tscn")


# ================================================================ 左侧地块信息卡
func _build_info_card() -> void:
	_info_card = Kit.card(Kit.SURF, 10, f(10), Kit.GOLD, 0.5, 2)
	_info_card.position = Vector2(f(10), f(80))
	_info_card.custom_minimum_size = Vector2(f(224), 0)
	_info_card.size = Vector2(f(224), f(300))
	_info_card.visible = false
	add_child(_info_card)

	var v := Kit.vbox(int(f(5)))
	Kit.card_body(_info_card).add_child(v)

	_info_head = _lbl("地块", f(13), Kit.TXT)
	_info_head.add_theme_color_override("font_color", Kit.TXT)
	v.add_child(_info_head)
	v.add_child(Kit.hairline(0.9))

	_info_rows = Kit.vbox(int(f(4)))
	v.add_child(_info_rows)


func _show_tile_info(cell: Vector2i) -> void:
	var d: Dictionary = _map.info_of(cell)
	_info_head.text = "%s  Lv.%d" % [String(d.name), int(d.level)]

	for c in _info_rows.get_children():
		c.queue_free()

	_info_rows.add_child(_kv_row("类型", String(d.kind), Kit.GOLD))
	_info_rows.add_child(_kv_row("州域", String(d.get("region", "荒野")), Kit.TXT))
	_info_rows.add_child(_kv_row("归属", String(d.owner_name),
		Kit.GREEN if d.owner == 1 else (Kit.TXT_2 if d.owner == 0 else Kit.RED)))
	_info_rows.add_child(_kv_row("坐标", "%d,%d" % [cell.x, cell.y], Kit.TXT_2))
	if int(d.force) > 0:
		_info_rows.add_child(_kv_row("守军", _num(int(d.force)), Kit.RED))
	_info_rows.add_child(Kit.hairline(0.5))
	var y: Dictionary = d.yield
	for k in ["粮", "木", "石", "铁"]:
		_info_rows.add_child(_kv_row(k, "+%d/秒" % int(y[k]),
			Kit.GOLD if k == "粮" else (Kit.GREEN if k == "木" else (Kit.TXT_2 if k == "石" else Kit.CYAN))))
	if bool(d.get("is_node", false)):
		_info_rows.add_child(Kit.hairline(0.5))
		if int(d.owner) == 1:
			var lb := _lbl("已收入版图", f(12), Kit.GREEN, HORIZONTAL_ALIGNMENT_CENTER)
			_info_rows.add_child(lb)
		else:
			var b := Kit.gold_btn("出征  ⚔", f(150), f(30), f(13))
			b.tooltip_text = "派最强一支部队前往占领"
			b.pressed.connect(func(): _do_attack(cell))
			_info_rows.add_child(b)

	var close := Kit.board_btn("关闭", f(64), f(26), f(11))
	close.pressed.connect(_hide_tile_info)
	_info_rows.add_child(close)

	_task_card.visible = false
	_info_card.visible = true
	await get_tree().process_frame
	_info_card.size = Vector2(f(224), _info_card.get_combined_minimum_size().y)


## QA 用：自动走一遍「选地 → 看地块卡 → 出征 → 行军 → 战报 → 领土/产出变化」
func demo_worldmap(grab: Callable) -> void:
	var out := "E:/f2/fanby/khd/docs/shots/hud/world13_map_panel.png"
	for a in OS.get_cmdline_user_args():
		if String(a).begins_with("--out="):
			out = String(a).substr(6)
	await get_tree().process_frame
	await get_tree().create_timer(0.3).timeout
	await grab.call(out.get_basename() + "_a_before.png")
	_open_world_map()
	await get_tree().process_frame
	await get_tree().create_timer(0.5).timeout
	print("[demo] 世界地图面板 州数=", _map.regions().size(), " 城寨=", _map_city_count())
	if is_instance_valid(_world_layer):
		var cd = _world_layer.get_child(1).get_child(0)
		print("[demo] layer=", _world_layer.size, " card=", cd.size, " pos=", cd.global_position,
			" vis=", cd.visible, " min=", cd.get_combined_minimum_size())
	await grab.call(out)


func demo_regionjump(grab: Callable) -> void:
	var out := "E:/f2/fanby/khd/docs/shots/hud/world14_region_jump.png"
	for a in OS.get_cmdline_user_args():
		if String(a).begins_with("--out="):
			out = String(a).substr(6)
	await get_tree().process_frame
	var rs: Array = _map.regions()
	var r: Dictionary = rs[3]
	var cell: Vector2i = r["cell"]
	print("[demo] 跳转前 相机=", _map.camera_cell(), " 目标州=", r["name"], " 锚点=", cell)
	_map.zoom = 0.9
	_map.center_on(cell)
	await get_tree().process_frame
	await get_tree().create_timer(0.4).timeout
	print("[demo] 跳转后 相机=", _map.camera_cell(), " 州=", _map.region_of(_map.camera_cell()))
	await grab.call(out)


func demo_attack(grab: Callable) -> void:
	var out := "E:/f2/fanby/khd/docs/shots/hud/world_attack"
	for a in OS.get_cmdline_user_args():
		if String(a).begins_with("--out="):
			out = String(a).substr(6).get_basename()
	var target: Vector2i = _map.nearest_target(_map.capital())
	print("[demo] 目标 = ", target, " 出发前 领土=", _map.state()["owned"], " 产出=", _map.state()["rate"])
	_map.selected = target
	_map.center_on(target)
	_show_tile_info(target)
	await get_tree().create_timer(0.35).timeout
	await grab.call(out + "_1_地块卡.png")
	_do_attack(target)
	await get_tree().create_timer(1.6).timeout
	await grab.call(out + "_2_行军.png")
	var guard := 0
	while _map.busy() and guard < 200:
		guard += 1
		await get_tree().create_timer(0.1).timeout
	await get_tree().create_timer(0.5).timeout
	print("[demo] 战后 归属=", _map.owner_of(target), " 领土=", _map.state()["owned"],
		" 产出=", _map.state()["rate"], " 战力=", _map.state()["power"])
	await grab.call(out + "_3_战报.png")


func _do_attack(cell: Vector2i) -> void:
	var err: String = _map.attack(cell)
	if err.is_empty():
		_toast("部队出征，目标 %d,%d" % [cell.x, cell.y], Kit.GOLD)
	else:
		_toast(err, Kit.RED)


func _hide_tile_info() -> void:
	_info_card.visible = false
	_task_card.visible = true


func _kv_row(k: String, v: String, col: Color) -> Control:
	var row := Kit.hbox(0)
	var kl := _lbl(k, f(11), Kit.TXT)
	kl.custom_minimum_size = Vector2(f(58), 0)
	row.add_child(kl)
	var vl := _lbl(v, f(11), col)
	vl.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	vl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(vl)
	return row


# ================================================================ 左下聊天预览
func _build_chat_preview() -> void:
	var wrap := Control.new()
	wrap.anchor_top = 1.0
	wrap.anchor_bottom = 1.0
	wrap.offset_left = f(10)
	wrap.offset_right = f(10) + f(400)
	wrap.offset_top = -f(90)
	wrap.offset_bottom = -f(6)
	add_child(wrap)

	var acts := Kit.hbox(int(f(5)))
	acts.anchor_left = 1.0
	acts.anchor_right = 1.0
	acts.offset_left = -f(64)
	acts.offset_right = 0
	acts.offset_top = 0
	acts.offset_bottom = f(22)
	wrap.add_child(acts)

	var b_friend := Kit.round_btn("友", f(22), Kit.CYAN, f(11))
	b_friend.tooltip_text = "好友"
	b_friend.pressed.connect(func(): _open_simple("好友", "在线 12 人", _rows_friends()))
	acts.add_child(b_friend)

	var b_mail := Kit.round_btn("邮", f(22), Kit.GOLD, f(11))
	b_mail.tooltip_text = "邮件"
	b_mail.pressed.connect(func(): _open_simple("邮件", "未读 3 封", _rows_mail()))
	acts.add_child(b_mail)

	var bubble := PanelContainer.new()
	bubble.anchor_top = 1.0
	bubble.anchor_bottom = 1.0
	bubble.offset_left = 0
	bubble.offset_right = f(400)
	bubble.offset_top = -f(52)
	bubble.offset_bottom = 0
	bubble.add_theme_stylebox_override("panel",
		Kit.sb(Color(0, 0, 0, 0.3), int(f(8)), Color(1, 1, 1, 0.2), 1))
	wrap.add_child(bubble)

	var bm := MarginContainer.new()
	bm.add_theme_constant_override("margin_left", int(f(8)))
	bm.add_theme_constant_override("margin_right", int(f(8)))
	bubble.add_child(bm)
	var bv := VBoxContainer.new()
	bv.alignment = BoxContainer.ALIGNMENT_CENTER
	bv.add_theme_constant_override("separation", 0)
	bm.add_child(bv)
	bv.add_child(_chat_line("【世界】夜风：", "谁在 142,87 附近？一起打野", Kit.CYAN))
	bv.add_child(_chat_line("【世界】老白：", "要塞 3 点集合，缺前排", Kit.TXT_3))


func _chat_line(who: String, msg: String, col: Color) -> Control:
	var h := Kit.hbox(0)
	var w := _lbl(who, f(11), col)
	w.add_theme_color_override("font_color", col)
	h.add_child(w)
	var m := _lbl(msg, f(11), Kit.TXT)
	m.clip_text = true
	m.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	h.add_child(m)
	return h


# ================================================================ 底部黄色按钮排
func _build_bottom_menu() -> void:
	var row := Kit.hbox(int(f(8)))
	row.anchor_top = 1.0
	row.anchor_bottom = 1.0
	row.offset_left = f(10) + f(400) + f(14)
	row.offset_top = -f(44)
	row.offset_bottom = -f(6)
	add_child(row)

	var items := [
		["武将", "res://ui/panels/HeroList.tscn"],
		["技能", ""],
		["联盟", ""],
		["排行", ""],
		["商城", "res://ui/panels/Shop.tscn"],
		["设置", ""],
	]
	for it in items:
		var b := Kit.gold_btn(it[0], f(74), f(38), f(15))
		row.add_child(b)
		var path: String = it[1]
		var label: String = it[0]
		if path.is_empty():
			b.pressed.connect(func(): _open_named(label))
		else:
			b.pressed.connect(func(): _open_panel(path))


func _open_named(label: String) -> void:
	match label:
		"技能":
			_open_simple("技能", "兵种技能（hero_type_skill）", _rows_skills())
		"联盟":
			_open_simple("联盟", "联盟等级（union_level）", _rows_union())
		"排行":
			_open_simple("排行", "战力榜（hero 表按攻击排序）", _rows_rank())
		"设置":
			_open_simple("设置", "本地偏好", _rows_settings())
		_:
			pass


func _rows_friends() -> Array:
	var out := []
	for n in ["夜风", "老白", "灰烬", "铁砧", "迷雾女士"]:
		out.append([n, "在线" if n != "铁砧" else "3 小时前", Kit.GREEN if n != "铁砧" else Kit.TXT_3])
	return out


func _rows_mail() -> Array:
	var out := []
	for r in Tables.all("notice"):
		if r is Dictionary:
			out.append([Lang.t(String(r.get("notice_title", "系统"))), "未读", Kit.GOLD])
	if out.is_empty():
		out.append(["系统公告", "未读", Kit.GOLD])
	return out


func _rows_skills() -> Array:
	var out := []
	for r in Tables.all("hero_type"):
		if not (r is Dictionary):
			continue
		var tid := int(r.get("hero_type_id", 0))
		var nm := Lang.t(String(r.get("name", "")))
		if nm.is_empty() or nm.begins_with("Arms_"):
			nm = String(r.get("short_name", "兵种 %d" % tid))
		var n := 0
		for s in Tables.find("hero_type_skill", "id", tid):
			n += 1
		out.append([nm, "技能 %d" % n, Kit.TXT_2])
	return out


func _rows_union() -> Array:
	var out := []
	for r in Tables.all("union_level"):
		if not (r is Dictionary):
			continue
		var lv := int(r.get("level_id", 0))
		var people := int(r.get("people_max", 0))
		var wood := int(r.get("wood_add", 0))
		out.append(["联盟 Lv.%d" % lv, "人数 %d · 木 +%d" % [people, wood],
			Kit.GOLD if out.is_empty() else Kit.TXT_2])
		if out.size() >= 20:
			break
	return out


func _rows_rank() -> Array:
	var rows: Array = Tables.all("hero")
	var arr := []
	for r in rows:
		if r is Dictionary:
			var nm := Lang.t(String(r.get("name", "")))
			if nm.is_empty() or nm.contains("未开放"):
				continue
			arr.append([nm, int(r.get("attack_base", 0)), int(r.get("quality", 0))])
	arr.sort_custom(func(a, b): return a[1] > b[1])
	var out := []
	for i in mini(15, arr.size()):
		out.append(["%d. %s" % [i + 1, arr[i][0]], _num(arr[i][1]), Kit.GOLD if i < 3 else Kit.TXT_2])
	return out


func _rows_settings() -> Array:
	return [
		["音乐音量", "60%", Kit.TXT],
		["音效音量", "80%", Kit.TXT],
		["画质", "高", Kit.GREEN],
		["镜头角度", "60° 等距", Kit.TXT_2],
		["版本", "0.2.30", Kit.TXT_3],
	]




# ================================================================ 右下招募
func _build_recruit() -> void:
	var tex: Texture2D = load("res://assets/ui/zq/recruit.png")
	var b := TextureButton.new()
	b.texture_normal = tex
	b.ignore_texture_size = true
	b.stretch_mode = TextureButton.STRETCH_KEEP_ASPECT_CENTERED
	b.anchor_left = 1.0
	b.anchor_right = 1.0
	b.anchor_top = 1.0
	b.anchor_bottom = 1.0
	b.offset_left = -f(12) - f(78)
	b.offset_right = -f(12)
	b.offset_top = -f(8) - f(112)
	b.offset_bottom = -f(8)
	b.tooltip_text = "招募"
	b.pressed.connect(func(): _open_simple("招募", "点将台（招募池占用待接后端）", _rows_gacha()))
	add_child(b)


func _rows_gacha() -> Array:
	return [
		["单次招募", "300 金", Kit.GOLD],
		["十连招募", "2,700 金", Kit.GOLD],
		["保底进度", "12 / 40", Kit.TXT_2],
	]


# ================================================================ 镜头按钮
func _build_camera_buttons() -> void:
	var col := Kit.vbox(int(f(6)))
	col.anchor_left = 1.0
	col.anchor_right = 1.0
	col.anchor_top = 1.0
	col.anchor_bottom = 1.0
	col.offset_left = -f(12) - f(78) - f(8) - f(34)
	col.offset_right = -f(12) - f(78) - f(8)
	col.offset_top = -f(8) - f(34) * 3 - f(12)
	col.offset_bottom = -f(8)
	add_child(col)

	var b_in := Kit.round_btn("+", f(34), Kit.TXT, f(17))
	b_in.tooltip_text = "放大"
	b_in.pressed.connect(func(): _map.zoom_step(1.15))
	col.add_child(b_in)

	var b_out := Kit.round_btn("−", f(34), Kit.TXT, f(17))
	b_out.tooltip_text = "缩小"
	b_out.pressed.connect(func(): _map.zoom_step(1.0 / 1.15))
	col.add_child(b_out)

	var b_home := Kit.round_btn("城", f(34), Kit.GOLD, f(13))
	b_home.tooltip_text = "回到主城"
	b_home.pressed.connect(func(): _map.center_on(_city))
	col.add_child(b_home)


# ================================================================ 通用面板
func _open_panel(path: String) -> void:
	if _opened.has(path) and is_instance_valid(_opened[path]):
		_opened[path].move_to_front()
		return
	var ps := load(path) as PackedScene
	if ps == null:
		Log.err("面板加载失败：" + path)
		return
	var inst: Control = ps.instantiate()
	inst.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(inst)
	_opened[path] = inst


func _open_simple(title: String, subtitle: String, rows: Array) -> void:
	var key := "simple:" + title
	if _opened.has(key) and is_instance_valid(_opened[key]):
		_opened[key].move_to_front()
		return

	var shell := PanelShell.create(title, subtitle, f(520), f(620))
	var list := Kit.vbox(int(f(2)))
	list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	shell.body.add_child(list)

	if rows.is_empty():
		list.add_child(_lbl("暂无数据", 15, Kit.TXT_3))
	for r in rows:
		list.add_child(Kit.hairline(0.35))
		var row := HBoxContainer.new()
		row.custom_minimum_size = Vector2(0, f(34))
		row.add_theme_constant_override("separation", int(f(8)))
		list.add_child(row)

		var nm := _lbl(String(r[0]), f(12), Kit.TXT)
		nm.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		nm.clip_text = true
		row.add_child(nm)
		var col: Color = r[2] if r.size() > 2 else Kit.TXT_2
		row.add_child(_lbl(String(r[1]), f(12), col))

	var close_btn := Kit.gold_btn("关闭", f(72), f(32), f(13))
	close_btn.pressed.connect(shell.close)
	shell.foot.add_child(close_btn)
	shell.with_close_button()
	add_child(shell)
	_opened[key] = shell


# ================================================================ 世界地图面板
## 用 APK 里的整幅大陆图（02_sprites_loose/jpg/jp_0012.jpg，554×546，含 10 州州界与中心禁地）
## 这张图是原版「世界地图」面板的底图，不是主视角等距地表 —— 与 1250×1250 世界坐标无仿射关系
## （用 client_mini_map_name 的 322 个点对拟合，中位残差 86px / 图宽仅 554px，装不进去）。
var _world_layer: Control = null


func _open_world_map() -> void:
	if is_instance_valid(_world_layer):
		_world_layer.move_to_front()
		return

	var layer := Control.new()
	layer.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	layer.mouse_filter = Control.MOUSE_FILTER_STOP
	add_child(layer)

	var dim := ColorRect.new()
	dim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	dim.color = Color(0, 0, 0, 0.62)
	dim.name = "dim"
	dim.gui_input.connect(func(e):
		if e is InputEventMouseButton and e.pressed and e.button_index == MOUSE_BUTTON_LEFT:
			_close_world_map())
	layer.add_child(dim)

	var card := Kit.card(Kit.SURF, 10, int(f(14)), Kit.GOLD, 0.55, 2)
	var mid := CenterContainer.new()
	mid.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mid.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(mid)
	mid.add_child(card)
	_world_layer = layer

	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", int(f(8)))
	Kit.card_body(card).add_child(box)

	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", int(f(10)))
	box.add_child(head)
	var title := _lbl("世界地图", int(f(16)), Kit.GOLD)
	head.add_child(title)
	var sub := _lbl("297 座城寨 · 主城 %s" % _city_name, int(f(11)), Kit.TXT_3, HORIZONTAL_ALIGNMENT_RIGHT)
	sub.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(sub)

	# 底图：554×546 原尺寸，外面套 2px 金框
	var frame := Panel.new()
	frame.add_theme_stylebox_override("panel", Kit.sb(Color(0, 0, 0, 0.35), int(f(4)), Kit.GOLD, 2, 0))
	frame.custom_minimum_size = Vector2(554 + int(f(8)), 546 + int(f(8)))
	box.add_child(frame)

	var tex := TextureRect.new()
	tex.texture = load("res://assets/ui/worldmap/world_map.jpg")
	tex.position = Vector2(int(f(4)), int(f(4)))
	tex.size = Vector2(554, 546)
	tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	tex.stretch_mode = TextureRect.STRETCH_SCALE
	frame.add_child(tex)

	# 州栏：点一下把主相机挪到该州锚点
	var chips := HFlowContainer.new()
	chips.add_theme_constant_override("h_separation", int(f(6)))
	chips.add_theme_constant_override("v_separation", int(f(6)))
	box.add_child(chips)
	for r in _map.regions():
		var b := Kit.board_btn("%d · %s" % [int(r["id"]), String(r["name"])], int(f(96)), int(f(30)), int(f(12)))
		b.tooltip_text = "跳转到 %s（%d,%d）" % [String(r["name"]), int(r["cell"].x), int(r["cell"].y)]
		var cell: Vector2i = r["cell"]
		b.pressed.connect(func():
			_map.zoom = 0.9
			_map.center_on(cell)
			_close_world_map()
			_toast("已跳转：" + String(r["name"]), Kit.GOLD))
		chips.add_child(b)

	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	foot.add_theme_constant_override("separation", int(f(8)))
	box.add_child(foot)
	var b_home := Kit.board_btn("回主城", int(f(76)), int(f(32)), int(f(12)))
	b_home.pressed.connect(func():
		_map.zoom = 1.0
		_map.center_on(_city)
		_close_world_map())
	foot.add_child(b_home)
	var b_close := Kit.gold_btn("关闭", int(f(76)), int(f(32)), int(f(13)))
	b_close.pressed.connect(_close_world_map)
	foot.add_child(b_close)


func _close_world_map() -> void:
	if is_instance_valid(_world_layer):
		_world_layer.queue_free()
	_world_layer = null


func _map_city_count() -> int:
	return _map.city_cluster_count() if _map.has_method("city_cluster_count") else 297


func _open_marks() -> void:
	var rows := []
	for c in _marks:
		rows.append(["坐标 %d,%d" % [c.x, c.y], "已标记", Kit.TXT_2])
	if rows.is_empty():
		rows.append(["还没有标记", "点击地块即标记", Kit.TXT_3])
	_open_simple("标记", "最近 %d 个标记点" % _marks.size(), rows)


# ================================================================ 工具
func _lbl(text: String, size: int, col: Color, align := HORIZONTAL_ALIGNMENT_LEFT) -> Label:
	var l := Kit.lbl(text, size, col, align)
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	return l


func _num(v: Variant) -> String:
	var n := int(v)
	var s := str(absi(n))
	var o := ""
	var c := 0
	for i in range(s.length() - 1, -1, -1):
		o = s[i] + o
		c += 1
		if c % 3 == 0 and i > 0:
			o = "," + o
	return ("-" if n < 0 else "") + o
