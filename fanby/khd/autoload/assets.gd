extends Node
## 原版资源访问。业务代码只使用逻辑图集/帧名，不依赖 APK 混淆文件名。

const MANIFEST := "res://assets/manifest/v52_assets.json"
var frames: Dictionary = {}
var atlases: Dictionary = {}
var loose: Dictionary = {}
var available: bool = false

func _ready() -> void:
	if not FileAccess.file_exists(MANIFEST):
		Log.warn("原版资源 manifest 尚未生成：" + MANIFEST)
		return
	var data: Variant = JSON.parse_string(FileAccess.get_file_as_string(MANIFEST))
	if not data is Dictionary:
		Log.err("原版资源 manifest 解析失败")
		return
	for atlas in data.get("atlases", []):
		if atlas is Dictionary:
			atlases[str(atlas.get("logical", ""))] = atlas
	for frame in data.get("frames", []):
		if frame is Dictionary:
			var key := frame_key(str(frame.get("atlas", "")), str(frame.get("name", "")))
			frames[key] = str(frame.get("res_path", ""))
	for item in data.get("loose", []):
		if item is Dictionary:
			loose[str(item.get("logical", ""))] = str(item.get("res_path", ""))
	available = true
	Log.info("原版资源索引：%d 帧 / %d 散图" % [frames.size(), loose.size()])

func frame_key(atlas: String, frame: String) -> String:
	return "%s|%s" % [atlas, frame]

func frame(atlas: String, frame: String) -> Texture2D:
	var path: String = frames.get(frame_key(atlas, frame), "")
	if path.is_empty() or not ResourceLoader.exists(path):
		return null
	return load(path)

func loose_texture(logical: String) -> Texture2D:
	var path: String = loose.get(logical, "")
	if path.is_empty() or not ResourceLoader.exists(path):
		return null
	return load(path)

func apply_frame(texture_rect: TextureRect, atlas: String, frame: String) -> void:
	if texture_rect == null:
		return
	var tex := frame(atlas, frame)
	if tex:
		texture_rect.texture = tex
		texture_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		texture_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED

func apply_button(button: Button, atlas: String, normal: String, pressed: String = "") -> void:
	var tex := frame(atlas, normal)
	if tex == null:
		return
	for state in ["normal", "pressed", "hover"]:
		var sb := StyleBoxTexture.new()
		sb.texture = frame(atlas, pressed if state == "pressed" and pressed != "" else normal)
		sb.texture_margin_left = 12
		sb.texture_margin_right = 12
		sb.texture_margin_top = 10
		sb.texture_margin_bottom = 10
		button.add_theme_stylebox_override(state, sb)
