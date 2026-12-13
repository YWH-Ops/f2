class_name PanelShell
extends Control
## 通用弹窗外壳：暗蒙层 + 居中大卡 + 标题栏（左标题/右工具位）+ 内容区 + 底栏。
##
## 用法：
##   var shell := PanelShell.create("任务", "共 167 条", 1520, 860)
##   shell.body.add_child(my_content)          # 内容区（自动撑满）
##   shell.foot.add_child(Kit.primary("领取"))  # 底栏（右对齐）
##   add_child(shell)
##   shell.close_requested.connect(...)        # 或默认 Esc/× 关闭自己

signal close_requested

var body: VBoxContainer
var foot: HBoxContainer
var title_bar: HBoxContainer

var _card: PanelContainer


static func create(title: String, subtitle := "", w := 1520.0, h := 860.0) -> PanelShell:
	var s := PanelShell.new()
	s.name = "PanelShell"
	s.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	s.mouse_filter = Control.MOUSE_FILTER_STOP
	s._build(title, subtitle, w, h)
	return s


func _build(title: String, subtitle: String, w: float, h: float) -> void:
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.58)
	dim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(dim)

	_card = Kit.card(Color(Kit.SURF.r, Kit.SURF.g, Kit.SURF.b, 0.98), Kit.R_LG, 0, Kit.GOLD, 0.65, 2)
	_card.clip_contents = true
	_card.anchor_left = 0.5
	_card.anchor_right = 0.5
	_card.anchor_top = 0.5
	_card.anchor_bottom = 0.5
	_card.offset_left = -w * 0.5
	_card.offset_right = w * 0.5
	_card.offset_top = -h * 0.5
	_card.offset_bottom = h * 0.5
	add_child(_card)

	var root := Kit.vbox(0)
	Kit.card_body(_card).add_child(root)

	# 标题栏
	var hm := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		hm.add_theme_constant_override(side, 18)
	root.add_child(hm)
	title_bar = Kit.hbox(12)
	hm.add_child(title_bar)
	title_bar.add_child(Kit.badge(title.substr(0, 1), Kit.GOLD, 40, 18))
	var tcol := Kit.vbox(0)
	title_bar.add_child(tcol)
	tcol.add_child(Kit.lbl(title, 26, Kit.TXT))
	if subtitle != "":
		tcol.add_child(Kit.lbl(subtitle, 13, Kit.TXT_3))

	root.add_child(_sep())

	# 内容区
	var cm := MarginContainer.new()
	for side in ["margin_left", "margin_right"]:
		cm.add_theme_constant_override(side, 18)
	cm.add_theme_constant_override("margin_top", 14)
	cm.add_theme_constant_override("margin_bottom", 14)
	cm.size_flags_vertical = Control.SIZE_EXPAND_FILL
	root.add_child(cm)
	body = Kit.vbox(12)
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cm.add_child(body)

	root.add_child(_sep())

	# 底栏
	var fm := MarginContainer.new()
	for side in ["margin_left", "margin_right", "margin_top", "margin_bottom"]:
		fm.add_theme_constant_override(side, 18)
	root.add_child(fm)
	foot = Kit.hbox(12)
	fm.add_child(foot)
	foot.add_child(Kit.spacer())


func add_tool(c: Control) -> Control:
	title_bar.add_child(c)
	return c


func _sep() -> ColorRect:
	var c := ColorRect.new()
	c.color = Color(1, 1, 1, 0.06)
	c.custom_minimum_size = Vector2(0, 1)
	return c


func close() -> void:
	close_requested.emit()
	queue_free()


## 标题栏右侧标准关闭按钮（顺手放好）
func with_close_button() -> PanelShell:
	var b: Button = add_tool(Kit.sq_btn("×", 40, Kit.SURF_HI, Kit.TXT_2, 18)) as Button
	b.pressed.connect(close)
	return self


func _unhandled_key_input(e: InputEvent) -> void:
	var k := e as InputEventKey
	if k and k.pressed and k.keycode == KEY_ESCAPE:
		close()
