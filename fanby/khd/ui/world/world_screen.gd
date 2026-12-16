class_name WorldScreen
extends Control
## 世界地图导航。真实地块归属/行军协议接入前，只做静态表查询和地图定位。

var _map: Control
var _coord_x: LineEdit
var _coord_y: LineEdit
var _info: Label
var _regions: VBoxContainer
var _top_bar: MarginContainer
var _side: PanelContainer
var _bottom_card: PanelContainer

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	var bg := ColorRect.new()
	bg.color = Color("#111513")
	bg.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	bg.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(bg)
	_map = Control.new()
	_map.set_script(load("res://ui/map/iso_map.gd"))
	_map.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	_map.set("mock_ownership", false)
	_map.tile_picked.connect(_on_picked)
	add_child(_map)
	_build_top_bar()
	_build_regions()
	_build_bottom_card()

func _build_top_bar() -> void:
	_top_bar = MarginContainer.new()
	_top_bar.set_anchors_and_offsets_preset(PRESET_TOP_WIDE)
	_top_bar.offset_left = Layout.content_left()
	_top_bar.offset_right = Layout.content_left() + Layout.content_width() - Layout.viewport_size.x
	_top_bar.offset_top = Layout.safe_top + Layout.s(16)
	_top_bar.offset_bottom = Layout.safe_top + Layout.s(104)
	_top_bar.add_theme_constant_override("margin_left", Layout.s(20))
	_top_bar.add_theme_constant_override("margin_right", Layout.s(20))
	add_child(_top_bar)
	var bar := OriginalTheme.panel(Color(0.045, 0.043, 0.035, 0.95))
	_top_bar.add_child(bar)
	var top := OriginalTheme.hbox(10)
	bar.add_child(top)
	top.add_child(OriginalTheme.label("世界地图", 28, OriginalTheme.GOLD))
	top.add_child(OriginalTheme.spacer())
	_coord_x = _line("X")
	_coord_y = _line("Y")
	top.add_child(_coord_x)
	top.add_child(_coord_y)
	var go := OriginalTheme.button("定位", 19)
	go.custom_minimum_size.x = Layout.s(84)
	go.pressed.connect(_goto_coord)
	top.add_child(go)
	var close := OriginalTheme.button("返回", 19, false)
	close.custom_minimum_size.x = Layout.s(84)
	close.pressed.connect(func(): UIRouter.back())
	top.add_child(close)

func _build_regions() -> void:
	_side = OriginalTheme.panel(Color(0.05, 0.05, 0.04, 0.94))
	_side.anchor_left = 0.0
	_side.anchor_right = 0.0
	_side.anchor_top = 0.0
	_side.anchor_bottom = 1.0
	_side.offset_left = Layout.content_left() + Layout.content_width() - Layout.s(300) - Layout.s(24)
	_side.offset_right = Layout.content_left() + Layout.content_width() - Layout.s(24)
	_side.offset_top = Layout.safe_top + Layout.s(132)
	_side.offset_bottom = -Layout.safe_bottom - Layout.s(250)
	add_child(_side)
	var box := OriginalTheme.vbox(10)
	_side.add_child(box)
	box.add_child(OriginalTheme.label("州域", 23, OriginalTheme.GOLD))
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	box.add_child(scroll)
	_regions = OriginalTheme.vbox(8)
	_regions.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(_regions)
	for region in _map.regions():
		var b := OriginalTheme.button(str(region["name"]), 18, false)
		b.custom_minimum_size.x = 0
		b.pressed.connect(func(): _center(region["cell"]))
		_regions.add_child(b)

func _build_bottom_card() -> void:
	_bottom_card = OriginalTheme.panel(Color(0.045, 0.043, 0.035, 0.95))
	_bottom_card.anchor_left = 0.0
	_bottom_card.anchor_right = 1.0
	_bottom_card.anchor_top = 1.0
	_bottom_card.anchor_bottom = 1.0
	_bottom_card.offset_left = Layout.content_left() + Layout.s(24)
	_bottom_card.offset_right = Layout.content_left() + Layout.content_width() - Layout.s(24) - Layout.viewport_size.x
	_bottom_card.offset_top = -Layout.safe_bottom - Layout.s(208)
	_bottom_card.offset_bottom = -Layout.safe_bottom - Layout.s(24)
	add_child(_bottom_card)
	_info = OriginalTheme.label("地图图集待导入：当前仅显示静态区块表与州域导航。\n归属、守军与行军请求尚未接入。", 18, OriginalTheme.TEXT_DIM)
	_info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_info.size_flags_horizontal = SIZE_EXPAND_FILL
	_bottom_card.add_child(_info)

func _line(placeholder: String) -> LineEdit:
	var e := LineEdit.new()
	e.placeholder_text = placeholder
	e.custom_minimum_size = Vector2(Layout.s(60), Layout.s(54))
	e.add_theme_font_size_override("font_size", OriginalTheme.font_size(20))
	return e

func _center(cell: Vector2i) -> void:
	if cell.x > 0:
		_map.set("_center_cell", cell)
		_map.call("_center_on", cell)

func _goto_coord() -> void:
	var x := int(_coord_x.text)
	var y := int(_coord_y.text)
	if x > 0 and y > 0:
		_center(Vector2i(x, y))
		_on_picked(Vector2i(x, y))

func _on_picked(cell: Vector2i) -> void:
	var region: String = _map.region_of(cell)
	_info.text = "坐标 (%d, %d) · %s\n静态区块数据；服务器归属、守军和出征状态待接入。" % [cell.x, cell.y, region]
