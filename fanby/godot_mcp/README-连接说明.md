# Godot MCP 连接说明

本机已装好 **Coding-Solo/godot-mcp 0.1.0**（本地安装，不走 npx 每次下载），并写进 4 个客户端配置。

## 已注册的服务器

| 客户端 | 配置文件 | 状态 |
|---|---|---|
| Jan | `%APPDATA%\Jan\data\mcp_config.json` | 已写入（`active: true`，原有 6 个服务器保留） |
| 通义灵码 | `%APPDATA%\Lingma\SharedClientCache\mcp.json` | 已写入 |
| Qoder | `%USERPROFILE%\.qoder\mcp.json` | 已写入（Qoder 若只认界面里加的，见下方“排错”） |
| Godot 工程 `khd` | `E:\f2\fanby\khd\.mcp.json` | 已写入（工程级标准格式，Claude Code / Cursor / 新版 Qoder 会读） |

所有改动都先备份成 `<文件名>.bak-<时间戳>`，只新增 `godot` 这一项，没动别的服务器。

## 注册内容

```json
"godot": {
  "command": "D:\\nvm\\v24.5.0\\node.exe",
  "args": ["E:\\f2\\fanby\\godot_mcp\\node_modules\\godot-mcp\\build\\index.js"],
  "env": { "GODOT_PATH": "E:\\ly\\ly\\godot_cn.exe" }
}
```

`GODOT_PATH` 指向你的 `4.6.dev.custom_build` 中文版编辑器；换编辑器版本只改这一行。

## 连通性已验证

用配置里同一套 node + env 跑 stdio 握手，`initialize` → `tools/list` → 实调：

- `get_godot_version` → `4.6.dev.custom_build`
- `get_project_info(E:\f2\fanby\khd)` → `{"name":"khd","godotVersion":"4.6.dev.custom_build","structure":{"scenes":0,"scripts":0,"assets":1}}`

自测脚本：`python E:\f2\fanby\godot_mcp\smoke_test.py get_project_info`
（第二个参数可换工具名，第三个参数传 JSON 参数对象。）

## 服务器给出的 14 个工具

| 工具 | 必填参数 | 干什么 |
|---|---|---|
| `launch_editor` | `projectPath` | 打开 Godot 编辑器 |
| `run_project` | `projectPath` | 调试模式跑工程 |
| `get_debug_output` | — | 取运行日志/报错（调完逻辑必用） |
| `stop_project` | — | 停掉在跑的工程 |
| `get_godot_version` | — | 版本 |
| `list_projects` | `directory` | 扫目录下所有 Godot 工程 |
| `get_project_info` | `projectPath` | 工程结构统计 |
| `create_scene` | `projectPath` `scenePath` | 建 .tscn（指定根节点类型） |
| `add_node` | `projectPath` `scenePath` `nodeType` `nodeName` | 加节点 + 设属性 |
| `load_sprite` | `projectPath` `scenePath` `nodePath` `texturePath` | 给 Sprite2D 挂贴图 |
| `export_mesh_library` | `projectPath` `scenePath` `outputPath` | 3D 场景导 MeshLibrary（GridMap 用） |
| `save_scene` | `projectPath` `scenePath` | 存盘（可存变体） |
| `get_uid` | `projectPath` `filePath` | 取 Godot 4.4+ 的 UID |
| `update_project_uids` | `projectPath` | 重存资源刷新 UID 引用 |

注意：这套工具是**无头改文件**（起一个 headless Godot 跑注入脚本），不是接管你打开着的编辑器窗口。编辑器开着也能用，但改完的文件要在编辑器里重新加载才看得到。

## 排错

1. **客户端里看不到 godot**：重启客户端（配置是启动时读的）。Jan 在 Settings → MCP Servers 里应该有 `godot` 且 `active` 已勾。
2. **Qoder 不认 `.qoder\mcp.json`**：Qoder 用 SQLite 存配置的版本只认界面里加的——在 Qoder 的 MCP 面板点“手动配置/编辑 JSON”，粘贴上面那段 `"godot": {...}` 即可，内容一样。
3. **报 Godot Not Found**：`GODOT_PATH` 失效（换了编辑器目录），改配置里那个路径。
4. **想换安装位置/重装**：
   ```powershell
   cd E:\f2\fanby\godot_mcp
   npm install godot-mcp --no-audit --no-fund   # 装到本地 node_modules
   python install_mcp_config.py                  # 重新写 4 个客户端配置（自动备份）
   python smoke_test.py get_project_info         # 自测
   ```
5. **如果客户端只能用 npx 形式**：把 command/args 换成 `npx` + `["-y","godot-mcp"]`，但每次启动会去拉包，慢；本机已装好，不建议。
