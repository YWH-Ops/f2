class_name SettingsScreen
extends Control

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.65)
	dim.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	add_child(dim)
	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	margin.offset_left = Layout.content_left() + Layout.s(220)
	margin.offset_right = Layout.content_left() + Layout.content_width() - Layout.s(220) - Layout.viewport_size.x
	margin.offset_top = Layout.safe_top + Layout.s(220)
	margin.offset_bottom = -Layout.safe_bottom - Layout.s(220)
	add_child(margin)
	var panel := OriginalTheme.panel()
	panel.size_flags_horizontal = SIZE_EXPAND_FILL
	margin.add_child(panel)
	var box := OriginalTheme.vbox(16)
	panel.add_child(box)
	box.add_child(OriginalTheme.label("设置 / 联调信息", 28, OriginalTheme.GOLD))
	var info := OriginalTheme.label(
		"服务器：%s:%d\n账号：%s\n连接：%s\n玩家英雄：%d\n任务实例：%d\n资源帧索引：%d\n设计基准：1080×1920\n视口：%.0f×%.0f\n安全区：上 %.0f / 下 %.0f" % [
			Net.host, Net.port, Session.account, str(Net.connected),
			GameState.heroes.size(), GameState.tasks.size(), Assets.frames.size(),
			Layout.viewport_size.x, Layout.viewport_size.y, Layout.safe_top, Layout.safe_bottom
		], 19)
	info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(info)
	var close := OriginalTheme.button("返回游戏", 21)
	close.pressed.connect(func(): UIRouter.back())
	box.add_child(close)
