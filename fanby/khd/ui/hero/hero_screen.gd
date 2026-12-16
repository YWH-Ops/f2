class_name HeroScreen
extends Control
## 我的英雄列表与详情。只展示 GameState.heroes 中由 90005 下发的玩家实例。

var _list: VBoxContainer
var _detail_name: Label
var _detail_level: Label
var _detail_stats: Label
var _detail_state: Label
var _count: Label
var _selected: Dictionary = {}

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.65)
	dim.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	add_child(dim)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	var m := Layout.s(42)
	margin.offset_left = Layout.content_left() + m
	margin.offset_right = Layout.content_left() + Layout.content_width() - m - Layout.viewport_size.x
	margin.offset_top = Layout.safe_top + Layout.s(64)
	margin.offset_bottom = -Layout.safe_bottom - Layout.s(64)
	add_child(margin)
	var card := OriginalTheme.panel()
	margin.add_child(card)
	var root := OriginalTheme.vbox(12)
	card.add_child(root)
	var header := OriginalTheme.hbox(14)
	root.add_child(header)
	header.add_child(OriginalTheme.label("英雄", 32, OriginalTheme.GOLD))
	_count = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	header.add_child(_count)
	header.add_child(OriginalTheme.spacer())
	var close := OriginalTheme.button("关闭", 20, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	header.add_child(close)
	var content := HBoxContainer.new()
	content.size_flags_vertical = SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", Layout.s(18))
	root.add_child(content)
	var scroll := ScrollContainer.new()
	scroll.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.size_flags_stretch_ratio = 1.35
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	content.add_child(scroll)
	_list = OriginalTheme.vbox(10)
	_list.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(_list)
	_build_detail(content)
	GameState.heroes_changed.connect(_reload)
	_reload()

func _build_detail(parent: HBoxContainer) -> void:
	var panel := OriginalTheme.panel(Color(0.09, 0.078, 0.06, 1))
	panel.size_flags_horizontal = SIZE_EXPAND_FILL
	panel.size_flags_stretch_ratio = 1.0
	panel.size_flags_vertical = SIZE_EXPAND_FILL
	parent.add_child(panel)
	var box := OriginalTheme.vbox(18)
	panel.add_child(box)
	_detail_name = OriginalTheme.label("选择英雄", 30, OriginalTheme.GOLD)
	_detail_name.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_detail_name)
	_detail_level = OriginalTheme.label("", 22)
	box.add_child(_detail_level)
	_detail_state = OriginalTheme.label("", 18, OriginalTheme.TEXT_DIM)
	box.add_child(_detail_state)
	_detail_stats = OriginalTheme.label("", 20, OriginalTheme.TEXT)
	_detail_stats.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_detail_stats.size_flags_vertical = SIZE_EXPAND_FILL
	box.add_child(_detail_stats)
	var note := OriginalTheme.label("头像/立绘映射与加点、技能、进阶将在后续阶段接入。", 17, OriginalTheme.TEXT_DIM)
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(note)

func _reload() -> void:
	if not is_instance_valid(_list):
		return
	for c in _list.get_children():
		c.queue_free()
	var rows := GameState.hero_rows()
	_count.text = "%d 名已拥有" % rows.size()
	if rows.is_empty():
		var empty := OriginalTheme.label("暂无英雄数据。\n英雄列表来自登录后的 AttrHero / Tb_hero，不使用全表高品质角色冒充。", 20, OriginalTheme.TEXT_DIM)
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_list.add_child(empty)
		return
	for hero in rows:
		var b := OriginalTheme.button("", 20, false)
		b.text = "%s    Lv.%d    兵力 %d" % [hero["name"], hero["level"], hero["soldiers"]]
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.custom_minimum_size = Vector2(0, Layout.s(82))
		b.pressed.connect(func(): _show(hero))
		_list.add_child(b)
	if _selected.is_empty():
		_show(rows[0])
	else:
		for hero in rows:
			if hero["uid"] == _selected.get("uid"):
				_show(hero)
				break

func _show(hero: Dictionary) -> void:
	_selected = hero
	var static_row: Dictionary = hero["static"]
	_detail_name.text = "%s\n#%d" % [hero["name"], hero["hero_id"]]
	_detail_level.text = "等级 %d    进阶 +%d" % [hero["level"], hero["advance"]]
	_detail_state.text = "状态 %d    体力 %d    伤兵 %d" % [hero["state"], hero["energy"], hero["wounded"]]
	var attack := int(static_row.get("attack_base", 0))
	var defense := int(static_row.get("defence_base", 0))
	var intel := int(static_row.get("intel_base", 0))
	var speed := int(static_row.get("speed_base", 0))
	var siege := int(static_row.get("destroy_base", 0))
	_detail_stats.text = "攻击  %d\n防御  %d\n谋略  %d\n速度  %d\n攻城  %d\n\n带兵  %d\n经验  %d\n品质  %d" % [attack, defense, intel, speed, siege, hero["soldiers"], hero["exp"], hero["quality"]]
