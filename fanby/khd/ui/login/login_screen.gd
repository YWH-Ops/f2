class_name LoginScreen
extends Control
## 账号登录/选服/创角。真实连接由 Session 负责，本页只提交输入和显示状态。

var _status: Label
var _account: LineEdit
var _server: LineEdit
var _login_button: Button
var _offline_button: Button
var _create_box: VBoxContainer
var _role_name: LineEdit
var _create_button: Button
var _busy := false

func _ready() -> void:
	set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	mouse_filter = MOUSE_FILTER_STOP
	_build_background()
	_build_form()
	Session.state_changed.connect(_on_state_changed)
	Session.login_failed.connect(_on_failed)
	Net.connection_state_changed.connect(func(_s, m): _status.text = m)

func _build_background() -> void:
	var bg := ColorRect.new()
	bg.color = Color("#111820")
	bg.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	add_child(bg)
	var logo := Assets.loose_texture("Texture/LOGO.png")
	if logo:
		var tr := OriginalTheme.texture_rect(logo)
		tr.anchor_left = 0.5
		tr.anchor_right = 0.5
		tr.offset_left = -Layout.s(216)
		tr.offset_right = Layout.s(216)
		tr.offset_top = Layout.s(170)
		tr.offset_bottom = Layout.s(302)
		add_child(tr)
	var subtitle := OriginalTheme.label("星尘：燃烧之地", 30, OriginalTheme.GOLD)
	subtitle.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	subtitle.anchor_left = 0.0
	subtitle.anchor_right = 1.0
	subtitle.offset_top = Layout.s(318)
	subtitle.offset_bottom = Layout.s(370)
	add_child(subtitle)
	var version := OriginalTheme.label("v0.2.30 · Godot 竖屏重制 · 1080×1920", 16, OriginalTheme.TEXT_DIM)
	version.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	version.set_anchors_preset(PRESET_BOTTOM_WIDE)
	version.offset_top = -Layout.s(70)
	version.offset_bottom = -Layout.s(30)
	add_child(version)

func _build_form() -> void:
	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(PRESET_FULL_RECT)
	center.offset_top = Layout.s(100)
	center.offset_bottom = -Layout.s(100)
	add_child(center)
	var card := OriginalTheme.panel(Color(0.055, 0.05, 0.045, 0.94))
	card.custom_minimum_size = Vector2(Layout.s(520), 0)
	center.add_child(card)
	var box := OriginalTheme.vbox(18)
	card.add_child(box)
	var title := OriginalTheme.label("账号登录", 30, OriginalTheme.GOLD)
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(title)
	_account = _edit("账号", Session.account)
	box.add_child(_account)
	_server = _edit("服务器", "%s:%d" % [Net.host, Net.port])
	box.add_child(_server)
	_login_button = OriginalTheme.button("进入游戏", 26)
	_login_button.custom_minimum_size.y = Layout.s(76)
	_login_button.pressed.connect(_on_login)
	box.add_child(_login_button)
	_status = OriginalTheme.label("将连接本地服务端；默认账号 10001", 18, OriginalTheme.TEXT_DIM)
	_status.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_status.custom_minimum_size.x = Layout.s(460)
	box.add_child(_status)
	_offline_button = OriginalTheme.button("离线界面预览", 20, false)
	_offline_button.pressed.connect(func(): Session.offline_preview())
	box.add_child(_offline_button)
	_create_box = OriginalTheme.vbox(10)
	_create_box.visible = false
	box.add_child(_create_box)
	_create_box.add_child(OriginalTheme.label("尚未创建角色时，输入名称并创建", 18, OriginalTheme.TEXT_DIM))
	_role_name = _edit("角色名", "指挥官")
	_create_box.add_child(_role_name)
	_create_button = OriginalTheme.button("创建角色并进入", 22)
	_create_button.pressed.connect(_on_create)
	_create_box.add_child(_create_button)

func _edit(placeholder: String, value: String) -> LineEdit:
	var e := LineEdit.new()
	e.placeholder_text = placeholder
	e.text = value
	e.custom_minimum_size = Vector2(0, Layout.s(64))
	e.add_theme_font_size_override("font_size", OriginalTheme.font_size(22))
	var sb := StyleBoxFlat.new()
	sb.bg_color = Color("#1d1b18")
	sb.border_color = OriginalTheme.GOLD_DARK
	sb.set_border_width_all(1)
	sb.set_corner_radius_all(4)
	sb.content_margin_left = Layout.s(16)
	sb.content_margin_right = Layout.s(16)
	e.add_theme_stylebox_override("normal", sb)
	return e

func _on_login() -> void:
	if _busy:
		return
	Session.account = _account.text.strip_edges()
	if Session.account.is_empty():
		Session.account = "10001"
	_busy = true
	_login_button.disabled = true
	_status.text = "正在连接…"
	Session.start(_server.text.strip_edges())

func _on_create() -> void:
	var name := _role_name.text.strip_edges()
	if name.length() < 2:
		_status.text = "角色名至少 2 个字符"
		return
	_create_button.disabled = true
	Session.create_role(name)
	_status.text = "正在创建角色…"

func _on_state_changed(state: int, message: String) -> void:
	_status.text = message
	if state == Session.State.ENTERING:
		_create_box.visible = false
		_busy = false
		_login_button.disabled = false
	elif state == Session.State.IN_GAME:
		_busy = false
		_create_box.visible = false
	elif state == Session.State.NEED_CREATE:
		_busy = false
		_login_button.disabled = false
		_create_box.visible = true
		_create_button.disabled = false
	elif state == Session.State.ERROR:
		_busy = false
		_login_button.disabled = false
		_create_box.visible = false

func _on_failed(message: String) -> void:
	_status.text = message
	if Session.state == Session.State.ERROR:
		_status.text += "\n可先启动本地 Rust 服务端，或使用离线界面预览。"
	_busy = false
	_login_button.disabled = false
	_create_button.disabled = false
