extends Control
## 开发/QA 用：渲染面板/场景并截图。
##
## 任意场景：
##   godot --path <proj> --resolution 1920x1080 res://scenes/dev/Shot.tscn -- \
##         --scene=res://ui/hud/MainHUD.tscn --out=E:/shots/hud.png
## 单个面板：
##   ... -- --panel=Layer_MainBtmInterface --out=E:/shots/a.png
## 批量面板（逗号分隔，共用 --dir 目录）：
##   ... -- --panels=A,B,C --dir=E:/shots --from=res://scenes/panel

var _scene := ""
var _then := ""
var _panel := ""
var _panels: PackedStringArray = []
var _out := "user://shot.png"
var _dir := ""
var _base := "res://scenes/panel"
var _demo := ""


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--scene="):
			_scene = a.substr(8)
		elif a.begins_with("--then="):
			_then = a.substr(7)
		elif a.begins_with("--panel="):
			_panel = a.substr(8)
		elif a.begins_with("--panels="):
			_panels = a.substr(9).split(",")
		elif a.begins_with("--out="):
			_out = a.substr(6)
		elif a.begins_with("--dir="):
			_dir = a.substr(6)
		elif a.begins_with("--from="):
			_base = a.substr(7)
		elif a.begins_with("--demo="):
			_demo = a.substr(7)
	_guard()
	if not _scene.is_empty():
		await _shoot_path(_scene, _out, true)
	elif not _panel.is_empty():
		await _shoot_path(_base.path_join("%s.tscn" % _panel), _out)
	elif _panels.size() > 0 and not _dir.is_empty():
		var ok := 0
		for p in _panels:
			p = p.strip_edges()
			if p.is_empty():
				continue
			if await _shoot_path(_base.path_join("%s.tscn" % p), _dir.path_join(p + ".png")):
				ok += 1
		print("批量截图完成：", ok, "/", _panels.size(), " -> ", _dir)
	else:
		push_error("参数不足：需要 --scene= / --panel= / --panels=+--dir=")
		get_tree().quit(1)
		return
	get_tree().quit(0)


func _shoot_path(path: String, out_path: String, overlay := false) -> bool:
	if not ResourceLoader.exists(path):
		push_error("不存在：" + path)
		return false
	var ps: PackedScene = load(path)
	if ps == null:
		push_error("解析失败：" + path)
		return false
	var inst: Node = ps.instantiate()
	add_child(inst)
	if inst is Control:
		(inst as Control).position = Vector2.ZERO
		if not path.begins_with("res://ui/hud"):
			(inst as Control).set_anchors_and_offsets_preset(Control.PRESET_TOP_LEFT)
	# 叠一层（比如把面板盖在 HUD 上截图）
	if overlay and not _then.is_empty() and ResourceLoader.exists(_then):
		var ps2: PackedScene = load(_then)
		var inst2: Node = ps2.instantiate()
		add_child(inst2)
		if inst2 is Control:
			(inst2 as Control).set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	for i in 3:
		await get_tree().process_frame
	await RenderingServer.frame_post_draw
	if not _demo.is_empty() and inst.has_method("demo_" + _demo):
		await inst.call("demo_" + _demo, Callable(self, "_grab"))
		inst.queue_free()
		await get_tree().process_frame
		return true
	var img := get_viewport().get_texture().get_image()
	var err := img.save_png(out_path)
	print("截图 -> ", out_path, " err=", err, " size=", img.get_size())
	inst.queue_free()
	await get_tree().process_frame
	return err == OK


## 给 demo_* 流程用：抓一张当前画面
func _grab(path: String) -> void:
	await get_tree().process_frame
	await RenderingServer.frame_post_draw
	var img := get_viewport().get_texture().get_image()
	var err := img.save_png(path)
	print("截图 -> ", path, " err=", err, " size=", img.get_size())


func _guard() -> void:
	await get_tree().create_timer(60.0).timeout
	push_error("截图超时，强制退出")
	get_tree().quit(2)
