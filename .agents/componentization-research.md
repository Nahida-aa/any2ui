# iced 组件化 / 主题调研笔记

日期：2026-12-10

## 结论：真实产品都不用 `Component` trait

在以下仓库全局搜索 `widget::component` / `impl Component` / `component(...)`：

| 仓库 | 匹配数 | 实际情况 |
|---|---|---|
| iced（官方克隆 rev 98bd48fe0） | 3 | 仅 `examples/component/` 与 `widget/tests/component.rs` |
| iced-kit | 0 | — |
| libcosmic | 2 | 均为 `cosmic_theme` 里的 `Component` 语义色结构体，非 iced trait |
| cosmic-settings | 0 | — |
| cosmic-edit | 0 | — |
| halloy | 4 | 均为 `FocusedComponent`（键盘焦点概念），非 iced trait |
| aacode / any2ui | 0 | — |

即：**iced 的 `Component` trait 只有官方 example 和测试在用，产品级项目（COSMIC / Halloy / iced-kit / aacode）都不用。**

## 为什么产品不用 `Component` trait

### 1. state 归属问题：父级本来就得持有状态

MVU 应用里，组件状态需要被父级 `update` 读写（保存配置、切页、响应消息）。`Component::State` 存在 widget tree 内部，父级拿不到，反而要把状态再镜像一份到父模型 —— 两份状态要同步，更麻烦。Halloy 的 `State::view(&self, data...)` / aacode 的 `sidebar::view_with_groups(state, groups, ...)` 都是把 state 留在父模型，view 只读借用。

### 2. 消息已经能冒泡，不需要 `Event` 中间层

`Component` 引入 `Event`（组件内部）→ `Message`（父级）两层翻译，但实际产品用 `.map(Message::Sidebar)` / `impl From` 链 / 构造期闭包 `Fn(Args) -> ParentMessage` 就够了。COSMIC 的 `on_activate(Box<dyn Fn(Entity) -> Message>)`、Halloy 的 `query::Message` + 父级 `.map` 都是例子。

### 3. 生命周期与 `diff` 的心智负担

`Component` 有 `diff(&mut self, state)` / `listen()` / `mouse_interaction()` 等钩子，状态在 widget tree 里按实例托管。对于「侧边栏宽度」「当前选中项」这类需要在配置/持久化里读写的状态，放在 widget tree 里反而不如放父模型直观。

### 4. 与现有 fork/组件体系不兼容

COSMIC 用强 fork 的 iced + 自己的 `Widget` 实现（fork 里有 `Component` 但没用）；Halloy 用 squidowl fork；iced-kit 用 0.14。它们的组件都直接实现 `Widget` 或纯函数，没有迁移动力。

### 5. 适合 `Component` 的场景

真正适合的是「自包含、内部状态不与父级共享、只向上抛一个消息」的控件，如官方 `numeric_input` 示例（加减数字输入，状态只在组件内）。一旦状态和父级配置/持久化相关，还是父级持有更自然。

## 产品级组件化范式（值得抄）

### 通用模式

1. **state 归宿主**：`view(state, data..., theme, config) -> Element<Message>` 自由函数，只读借用。
2. **消息冒泡**：`.map(Message::Sidebar)` + `impl From<sub::Message> for Message` 链（COSMIC settings 用三层）。
3. **回调闭包设计**：有参数事件用 `Box<dyn Fn(Args) -> ParentMessage>`，无参数事件用固定 Message。
4. **上下文注入**：`&dyn Trait` / `Core` 对象传能力，不把整个父级借下去（Halloy `channels_context`、COSMIC `Core`）。
5. **主题**：COSMIC 用全局 `THEME: Mutex<Theme>` + iced `Catalog` 实现，`view()` 不传 theme；我们保留显式传参更适合测试。

### 文件参考

- `iced/examples/component/src/main.rs`：唯一官方 `Component` 用例
- `iced/examples/bezier_tool/src/main.rs:68`：`State::view<'a>(&'a self, curves: &'a [Curve])`
- `halloy/src/buffer/query.rs:56`：11 参数 `view`，产品级多参数组件
- `halloy/src/screen/dashboard.rs:1759`：8 参数 `view`
- `libcosmic/src/widget/segmented_button/{mod.rs,widget.rs}`：`Widget` + `tree::State<LocalState>` + 回调闭包
- `libcosmic/src/widget/dropdown/mod.rs`：`dropdown(selections, selected, on_selected)` + `popup_dropdown` 双泛型映射
- `cosmic-settings/page/src/{lib.rs,section.rs,binder.rs}`：`Page` trait + `Section::view::<Model>` + 三层 `.map`
- `cosmic-edit/src/text_box.rs:160`：builder 回调范式

## 对 any2ui 的决策

当前 `ProviderSidebar::view(state, entries, theme, button_layout, map_window_control)` 与 Halloy/aacode 同款，**保留自由函数形态和现有签名**。

**不引入 `Component` trait**：state 需要被 App 持久化/响应式读写，`Component::State` 放在 widget tree 不合适；且产品实践一致表明自由函数 + 父级 state 是更实用的选择。

### 修正：`map_window_control` 的 `Option` 必须保留

之前建议「改成泛型 `Fn` 去掉 Option」是**错的**：

- 全屏/最大化状态下没有窗口按钮组，右侧栏也不需要，`None` 是合法状态；
- 即使传 `Some`，`button_layout` 那一侧全为空时 `controls_group_with_padding` 仍返回 `None`；
- `MultiWorkspace::sidebar_views` 左右两侧消息类型不同，`&dyn Fn` 是必要的类型擦除。

已在 `sidebar.rs` / `sidebar_header.rs` 用注释说明 `None` 的语义，不改签名。

### 标题栏行为抽取：`title_bar_behavior`

侧栏占据窗口顶栏那一条时，需要和 `TitleBar` 有相同拖拽/双击最大化行为。已在 aa_ui_iced 抽出
[`components/title_bar_behavior.rs`](/home/aa/repos/lib_ls/aa-stack/packages/ui/aa_ui_iced/src/components/title_bar_behavior.rs)：
`title_bar_behavior(content, Option<&dyn Fn()->Message>, Option<&dyn Fn()->Message>)`，就是原
`TitleBar::view` 里的 `mouse_area` 包装；`TitleBar` 和 any2ui 的 `sidebar_header` 共用它。

iced 的限制：**Widget 拿不到 `&mut Window`**，窗口操作只能由 App 的 `update` 返回 Task，
所以必须层层传消息；这是架构限制，不是风格偏好。三个框架对比：
- gpui（Ely）：`drag_region(id, window, cx)` 直接调 `window.zoom_window()`，零回调参数；
- libcosmic：`header_bar().on_drag(Action::Drag).on_double_click(Action::Maximize)`，
  由 `Cosmic<A>` wrapper 统一把 `Action` 翻译成 Task；
- 原生 iced（我们）：只能由 `sidebar::view` 就地构造 `Message::DragWindow` /
  `Message::WindowControl(Maximize)`，App 里映射成 `window::toggle_maximize`（切换语义）。

`WindowControl::Maximize` 这个名字误导，但实际是 toggle，双击行为正确。

## 菜单组件与浮层目录

### Zed：`ContextMenu` 与 `PopoverMenu` 是正交组合，不是二选一

两者并存于 `zed/crates/ui/src/components/`：
- `context_menu.rs`（154KB）：**菜单的数据与交互**——条目、快捷键、子菜单、toggle 态、
  DismissEvent、键盘导航；是 Entity，`ContextMenu::build(window, cx, |menu,..| ..)`。
- `popover_menu.rs`（20KB）：**弹出壳**——trigger + `anchor/attach/offset` + 生命周期
  （`PopoverMenuHandle<M>` 可 show/hide/toggle）；内容由泛型 `M` 决定。

Zed 的真实用法是组合：`PopoverMenu::new("mode-selector").trigger(btn)
.menu(|w,cx| ContextMenu::build(w,cx,..))`。右键菜单也是 `right_click_menu(...).menu(ContextMenu::build(..))`。
判据：**ContextMenu = 内容模型；PopoverMenu / RightClickMenu = 宿主/定位元素**。

### gpui-kit 与 Ely

- gpui-kit：`crates/component/src/menu/` 下 `context_menu.rs` / `popup_menu.rs` /
  `dropdown_menu.rs` / `menu_item.rs` / `app_menu_bar.rs`，拆分思路与 Zed 一致。
- Ely：**没有 Zed 那种 context/popover 菜单拆分**（`menus/menu.rs` 是统一菜单模型），
  但有 `overlays/popover.rs` —— 通用浮层壳，`Popover::new(id, label, FnOnce->AnyElement)`，
  内容任意（可塞菜单），带 focus 接管/归还、outside click + Escape 关闭。
  概念上等价于 Zed 的「PopoverMenu 壳 + 任意内容」，只是命名不同。

### Ely 的 `overlays/` 目录：按浮层语义分类

`ely-core/src/overlays/mod.rs` 导出：`Dialog` / `AlertDialog` / `ConfirmDialog` /
`PromptDialog`（模态）、`Popover`、`FloatingToolbar` / `Peek`、`HoverCard`（悬停 500ms）、
`Lightbox` / `Slide`、`Spotlight` / `Tour`（命令面板/引导）。
判据是**浮层形态**（模态/悬停/聚焦/弹出），不是触发方式；菜单（`menus/`）不进 overlays，
因为它是导航/操作结构，即使视觉上弹出。

aa_ui_iced 已新建 `overlays/` 目录（commit aa-stack `b87f2a0`）：
- `Modal` = Zed 同款内容骨架（header / sections / footer，不含遮罩）；
- `Dialog` = Ely 同款外壳（遮罩 + 居中 + 点击外部关闭），内容可塞 Modal 或任意 Element。
any2ui 添加弹窗已改用 `Dialog + Modal`（commit `19097b7`）。
现有 context_menu / popover_menu / toast 仍在 `components/`，后续可逐步迁入 overlays/。

## Tabs 组件调研

### Zed：低层视觉组件 + 父级持有全部状态

- `zed/crates/ui/src/components/tab.rs` + `tab_bar.rs`：纯展示组件（`RenderOnce`，无 State/Message）。
  `Tab::toggle_state(bool)` 选中、`TabPosition::First/Middle/Last` 控制边框连续性、
  `start_slot/end_slot` 放图标/关闭按钮；`TabBar` 三段式（start / 可滚动 tabs / end 固定按钮）。
- 所有状态在 `zed/crates/workspace/src/pane.rs`：选中、关闭、拖拽排序（`.on_drag/.on_drop`）、
  pinned 分行都由父级用 `cx.listener` 驱动。组件只提供视觉与交互钩子。

### Ely：三套 tabs，按用途分层

- `ely-core/src/shell/tabs.rs`：窗口级浏览器式标签页（`WindowTab {id,title,icon}`），
  受控数据 + `Rc<dyn Fn>` 回调，拖拽重排用 `TabDrag {owner,from}` + owner 隔离。
- `ely-core/src/navigation/editor_tabs.rs`：编辑器文档标签（VS Code 风格），
  `EditorTab {dirty,pinned,preview,icon}`，dirty 圆点 hover 变关闭、中键关闭、
  右键菜单、溢出菜单、选中自动滚入但保留手动滚动。
- `ely-core/src/navigation/tabs.rs`：设置页/分区导航，滑动指示条 + 键盘导航，
  无关闭/拖拽。

### any2ui 的决策

若将来多 provider 做 tabs，采用 Ely `EditorTabs` 的**受控数据形态**（iced MVU 天然契合）：
组件只发 `TabSelected(id)/TabClosed(id)/TabReordered(from,to)` 消息，状态留 App；
借 `pinned`/`preview` 表达固定/临时 provider，`dirty` 表达配置未保存。
不需要 Zed 的 `TabPosition` 边框拼接（除非追求 VS Code 无缝视觉）。

**组件目录分类方向**：aa_ui_iced 已建 `overlays/`；下一步建 `navigation/`
（tabs / sidebar / nav_bar / breadcrumb 等导航类组件），与 `components/`（普通控件）、
`layouts/`（窗口壳）、`overlays/`（浮层）并列。Ely 正是这样按职责分一级目录。
