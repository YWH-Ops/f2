extends SceneTree
func _init():
	var dir := DirAccess.open("res://scenes/panel")
	var files: Array = []
	for f in dir.get_files():
		if f.ends_with(".tscn"):
			files.append(f)
	files.sort()
	var bad: Array = []
	var nodes := 0
	for f in files:
		var ps: PackedScene = load("res://scenes/panel/" + f)
		if ps == null:
			bad.append(f)
			continue
		var r: Node = ps.instantiate()
		nodes += r.find_children("*", "", true, false).size()
		r.free()
	print("面板总数=", files.size(), " 解析失败=", bad.size(), " 累计节点=", nodes)
	if bad.size() > 0:
		print("失败列表: ", bad)
	quit(0)
