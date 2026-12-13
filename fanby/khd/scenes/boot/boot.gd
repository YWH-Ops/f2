extends Control
## 启动场景：加载表/语言/字体校验 -> 打印体检报告 -> 进入外壳（M1 之后接）。
## 目前兼作 M0 验收：headless 跑一遍看有没有报错、表和图能不能 load 到。

@onready var info: Label = $Info

var _report: Array[String] = []


func _ready() -> void:
	Log.info("Boot 开始")
	await get_tree().process_frame
	_check_tables()
	_check_font()
	_check_sprites()
	_check_audio()
	info.text = "\n".join(_report)
	for line in _report:
		Log.info(line)
	Log.info("Boot 体检结束")
	# M1 起这里换成切到主界面外壳
	if OS.has_feature("headless"):
		get_tree().quit(0)


func _check_tables() -> void:
	var t := Tables
	_report.append("表：%d 张 / %d 行 / %d ms" % [t._rows.size(), t.total_rows(), t.load_ms])
	var hero: Dictionary = t.row("hero", 100001)
	_report.append("hero[100001] = %s" % [hero.get("name", "缺失")])
	_report.append("语言：%d 条，征兵=%s" % [Lang._t.size(), Lang.t("zhengbing")])


func _check_font() -> void:
	var f: FontFile = load("res://assets/fonts/NotoSansSC-VF.ttf")
	var theme_font: Font = ThemeDB.get_project_theme().default_font if ThemeDB.get_project_theme() else null
	var ok := f != null
	_report.append("CJK 字体：%s / 主题默认字体：%s" % [
		"OK" if ok else "缺失",
		theme_font.get_font_name() if theme_font else "未设置",
	])


func _check_sprites() -> void:
	var probes := [
		"res://assets/ui/atlas/ui_main_buttons/btn_close_normal.png",
		"res://assets/ui/atlas/ui_main_icons/army_icon.png",
		"res://assets/ui/loose/png/pn_0001.png",
		"res://assets/ui/loose/hero_portrait/he_0001.jpg",
	]
	var ok := 0
	for p in probes:
		if ResourceLoader.exists(p) and load(p) != null:
			ok += 1
		else:
			Log.warn("贴图取不到：" + p)
	_report.append("贴图抽查：%d/%d" % [ok, probes.size()])


func _check_audio() -> void:
	_report.append("音频：%d 条（ui/city_build=%s）" % [
		Audio._names.size(), "有" if Audio.has("city_build") else "无",
	])
