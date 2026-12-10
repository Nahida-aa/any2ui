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
