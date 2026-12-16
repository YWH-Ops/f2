extends Control
## 应用入口：登录页 <-> 游戏 HUD。

var _current: Control
var _capture_failures: PackedStringArray = PackedStringArray()
var _capture_wid := 0

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	Session.entered_game.connect(_show_game)
	_show_login()
	if OS.get_cmdline_user_args().has("--capture-login"):
		_capture_login()
	if OS.get_cmdline_user_args().has("--offline-preview"):
		Session.offline_preview()
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--capture-wid="):
			_capture_wid = int(arg.trim_prefix("--capture-wid="))
	if OS.get_cmdline_user_args().has("--autologin"):
		var server := ""
		for arg in OS.get_cmdline_user_args():
			if arg.begins_with("--server="):
				server = arg.trim_prefix("--server=")
			elif arg.begins_with("--account="):
				Session.account = arg.trim_prefix("--account=")
		Session.start(server)

func _show_login() -> void:
	_clear()
	var login: Control = load("res://ui/login/login_screen.gd").new()
	add_child(login)
	_current = login

func _show_game() -> void:
	_clear()
	var hud: Control = load("res://ui/hud/original_hud.gd").new()
	add_child(hud)
	_current = hud
	var scene := ""
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--capture-scene="):
			scene = arg.trim_prefix("--capture-scene=")
	if OS.get_cmdline_user_args().has("--capture-core"):
		scene = "all"
	if scene != "":
		_run_capture(scene)

func _clear() -> void:
	if is_instance_valid(_current):
		_current.queue_free()
		_current = null

func _settle(seconds: float = 0.45) -> void:
	await get_tree().process_frame
	await get_tree().process_frame
	await get_tree().create_timer(seconds).timeout
	await RenderingServer.frame_post_draw

func _capture_login() -> void:
	await _settle(0.3)
	_save_capture("login")
	get_tree().quit(0)

func _run_capture(scene: String) -> void:
	await _settle(1.0)
	if scene in ["all", "main"]:
		var hud := _current
		if hud.get("top") == null or hud.get("bottom") == null:
			_capture_failures.append("原版顶/底栏未实例化")
		_save_capture("main")
	if scene in ["all", "tasks"]:
		await _capture_panel("tasks", "res://ui/task/task_screen.tscn")
	if scene in ["all", "heroes"]:
		await _capture_panel("heroes", "res://ui/hero/hero_screen.tscn")
	if scene in ["all", "world"]:
		await _capture_panel("world", "res://ui/world/world_screen.tscn")
	if scene in ["all", "reports"]:
		await _capture_panel("reports", "res://ui/report/battle_report_screen.tscn")
	if scene in ["settings"]:
		await _capture_panel("settings", "res://ui/settings/settings_screen.tscn")
	if not _capture_failures.is_empty():
		for message in _capture_failures:
			push_error("UI capture: " + message)
		get_tree().quit(1)
	else:
		print("UI CAPTURE PASS: %s @ %s" % [scene, str(Layout.viewport_size)])
		get_tree().quit(0)

func _capture_panel(label: String, path: String) -> void:
	var panel := UIRouter.open(path, {}, UIRouter.Layer.POPUP)
	if label == "tasks":
		var wait_left := 12.0
		while GameState.task_rows().is_empty() and wait_left > 0.0:
			await get_tree().create_timer(0.25).timeout
			wait_left -= 0.25
	await _settle(0.55)
	if panel == null:
		_capture_failures.append(label + " 未打开")
		return
	var cards: Array[Control] = []
	for child in panel.get_children():
		if child is MarginContainer:
			for card in child.get_children():
				if card is Control:
					cards.append(card)
	if not cards.is_empty():
		var rect := cards[0].get_global_rect()
		var viewport := Rect2(Vector2.ZERO, Layout.viewport_size)
		if not viewport.encloses(rect):
			_capture_failures.append("%s 主卡片越界: %s" % [label, str(rect)])
	elif label != "world":
		_capture_failures.append(label + " 找不到主卡片")
	if label == "tasks":
		var title: Label = panel.get("_detail_title")
		if title == null or title.text == "选择任务":
			_capture_failures.append("任务详情未绑定真实任务")
	if label == "reports":
		var report_wait := 10.0
		while BattleReports.reports.is_empty() and report_wait > 0.0:
			await get_tree().create_timer(0.25).timeout
			report_wait -= 0.25
		if BattleReports.reports.is_empty() and Net.connected:
			_capture_failures.append("真实战报列表为空")
		elif not BattleReports.reports.is_empty():
			panel.call("_select", BattleReports.reports[0])
			var detail_wait := 5.0
			while not String(panel.get("_detail_atoms").text).contains("阵位") and detail_wait > 0.0:
				await get_tree().create_timer(0.25).timeout
				detail_wait -= 0.25
			if not String(panel.get("_detail_atoms").text).contains("兵力"):
				_capture_failures.append("战报详情未显示真实逐卡兵力")
	if label == "world" and _capture_wid > 0:
		var cell := Vector2i(_capture_wid / 10000, _capture_wid % 10000)
		panel.call("_center", cell)
		panel.call("_on_picked", cell)
		if _capture_wid == 6850612:
			panel.call("_request_guild_cities")
			await _settle(0.8)
			if panel.get("_guild_city_rows").is_empty():
				_capture_failures.append("我方城池列表未返回已占领城池")
		await _settle(0.8)
		var info: Label = panel.get("_info")
		if info == null or not info.text.contains("归属") or info.text.contains("选择地块"):
			_capture_failures.append("真实地块详情未刷新")
	if label == "world":
		for prop in ["_top_bar", "_side", "_bottom_card"]:
			var piece = panel.get(prop) as Control
			if piece == null or not Rect2(Vector2.ZERO, Layout.viewport_size).encloses(piece.get_global_rect()):
				_capture_failures.append("世界控件越界或缺失：" + prop)
	if OS.get_cmdline_user_args().has("--dump-layout"):
		_dump_layout(panel, 0, 16 if label == "tasks" else 4)
	_save_capture(label)
	UIRouter.back()
	await _settle(0.15)

func _dump_layout(node: Node, depth: int, max_depth: int) -> void:
	if depth > max_depth:
		return
	if node is Control:
		var c := node as Control
		print("LAYOUT ", "  ".repeat(depth), c.get_class(), ":", c.name,
			" pos=", str(c.position), " size=", str(c.size),
			" min=", str(c.get_combined_minimum_size()),
			" anchors=", str(Vector2(c.anchor_left, c.anchor_right)),
			(" text=" + str((c as Label).text) if c is Label else ""))
	for child in node.get_children():
		_dump_layout(child, depth + 1, max_depth)

func _save_capture(name: String) -> void:
	var size := Layout.viewport_size
	var dir := ProjectSettings.globalize_path("res://artifacts/phase1")
	DirAccess.make_dir_recursive_absolute(dir)
	var path := "%s/%s_%dx%d.png" % [dir, name, int(size.x), int(size.y)]
	var image := get_viewport().get_texture().get_image()
	var err := image.save_png(path)
	if err != OK:
		_capture_failures.append("截图保存失败 %s: %d" % [path, err])
	else:
		print("UI CAPTURE: ", path)
