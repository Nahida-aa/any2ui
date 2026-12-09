# any2ui

一个桌面端「工具控制面板」：把散落在不同目录、没有统一安装入口的软件能力集中起来，让人直接在 UI 里操作。

理念类似 agent 的工具调用，但消费者是人：provider 暴露工具（带 JSON Schema），UI 负责展示与执行。

## 核心：提供商策略（provider）

所有工具来源实现同一个 `Provider` 接口，UI 只面对 `list_tools` / `call_tool`，不关心背后是什么：

| 类型 | 运行时 | 工具来源 |
| --- | --- | --- |
| `mcp` | stdio 子进程（rmcp 3.9） | MCP server 的 `tools/list` |
| `justfile` | `just --dump --dump-format json` | 任意目录 justfile 里的 recipe |

justfile 天然可以看成「本地 MCP」：recipe 名 = 工具名，doc 注释 = 描述，参数 = JSON Schema。
我们只做这层投影，调用时把参数拼回 `just <recipe> ...` 的 argv，不经过 shell，也不会要求你先 `cd` 到对应目录（工作目录由 justfile 的位置决定）。

新增一种来源 = `ProviderConfig` 加一个变体 + `connect()` 加一个分支，UI 不用改。

## 目录

- `packages/contracts`：领域类型（配置、工具、结果、状态），无 IO
- `packages/storage`：`providers.json` 读写（原子写、0600）
- `packages/providers`：`Provider` trait + MCP/justfile 实现 + 测试用 fake MCP server
- `packages/apps/desktop`：Iced 应用（侧边栏、添加弹窗、工具列表、原始 JSON 调用）

## 左侧边栏（aacode 同款）

直接复用 aacode 的 `workspace` crate 作为窗口壳：

- 开合是 `MultiWorkspace` 里独立的 bool 状态，宽度归侧栏组件自己 clamp（200–480）；
- 主区是侧栏的兄弟节点，标题栏只属于主区（Zed 的 `[sidebar, workspace]` 结构）；
- 拖拽 resize 用叠在 `Stack` 上的透明 6px 手柄 + 全局指针事件（`chrome` 模块），双击重置宽度；
- 侧栏关闭时，标题栏左侧显示展开按钮；打开时由侧栏 header 接管，**加号（添加提供商）放在 header 右侧**，同时 `TitleBar` 隐藏左侧窗口按钮让位。

## 运行

```sh
just run          # 或 cargo run
just test         # 包含 MCP stdio / justfile 端到端测试
just check
```

配置文件位置：`$ANY2UI_HOME/providers.json`，未设置时是 `$XDG_CONFIG_HOME/any2ui/providers.json`。
环境变量里可以放密钥，写盘时会限制为 `0600`。

### 添加 MCP 提供商

填写名称、命令、参数、可选工作目录、可选环境变量（每行 `KEY=value`）。
应用会启动 stdio server、握手、列出工具；失败时侧边栏显示错误，可以点「重新连接」。

### 添加 justfile 提供商

填写名称并指向任意目录下的 justfile（可用文件选择器）。
应用读取该 justfile 的 recipe、文档注释和参数，生成工具列表；调用时自动在 justfile 所在目录执行。

## 当前边界（MVP）

已实现：添加 / 删除 / 重连 provider、列出工具、查看工具 JSON Schema、用原始 JSON 参数调用并查看结果。

下一步：

- 根据 `input_schema` 自动生成参数表单（不再手填 JSON）
- 工具命名空间（`mcp__server__tool`）与只读/破坏性提示的二次确认
- 远程 MCP（streamable HTTP）与配置里的 enable/timeout 开关
- provider 配置编辑（目前只能删除后重新添加）
