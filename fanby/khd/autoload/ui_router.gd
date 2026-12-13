extends Node
## 面板路由：五层 CanvasLayer + 栈式面板管理 + 安卓返回键。
## M0 只落骨架，M2 补齐遮罩/动画/互斥组。

const PANEL_DIR := "res://scenes/panel"

signal panel_opened(name_: String)
signal panel_closed(name_: String)

enum Layer { WORLD = 0, BG = 1, MAIN = 2, POPUP = 3, TIP = 4 }

var root: CanvasLayer

var _layers: Dictionary = {}
var _stack: Array[Control] = []


func _ready() -> void:
	root = CanvasLayer.new()
	root.name = "UIRoot"
	add_child(root)
	for l in [Layer.WORLD, Layer.BG, Layer.MAIN, Layer.POPUP, Layer.TIP]:
		var c := Control.new()
		c.name = "L%d" % l
		c.set_anchors_preset(Control.PRESET_FULL_RECT)
		c.mouse_filter = Control.MOUSE_FILTER_IGNORE if l < Layer.POPUP else Control.MOUSE_FILTER_STOP
		root.add_child(c)
		_layers[l] = c
	Log.info("UI 框架就绪：%d 层" % _layers.size())


func layer(l: int) -> Control:
	return _layers.get(l, _layers[Layer.MAIN])


## 打开面板：panel_path = "res://scenes/panel/xxx.tscn" 或 直接给面板名
func open(panel: Variant, args: Dictionary = {}, l: int = Layer.MAIN) -> Control:
	var path := ""
	if panel is String:
		path = panel if String(panel).ends_with(".tscn") else "%s/%s.tscn" % [PANEL_DIR, panel]
	if not ResourceLoader.exists(path):
		Log.warn("面板不存在：" + path)
		return null
	var ps: PackedScene = load(path)
	var inst: Control = ps.instantiate()
	inst.set_anchors_preset(Control.PRESET_FULL_RECT)
	layer(l).add_child(inst)
	_stack.append(inst)
	if inst.has_method("on_open"):
		inst.call("on_open", args)
	panel_opened.emit(inst.name)
	return inst


func back() -> bool:
	if _stack.is_empty():
		return false
	var top: Control = _stack.pop_back()
	if top.has_method("on_close"):
		top.call("on_close")
	panel_closed.emit(top.name)
	top.queue_free()
	return true


func close_all() -> void:
	while not _stack.is_empty():
		back()


func top() -> Control:
	return _stack.back() if not _stack.is_empty() else null


func _unhandled_input(e: InputEvent) -> void:
	if e.is_action_pressed("ui_cancel"):
		if back():
			get_viewport().set_input_as_handled()
