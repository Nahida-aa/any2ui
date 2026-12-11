//! 应用状态机：窗口壳（侧边栏开合/宽度）由 aacode 同款 `MultiWorkspace` 管，
//! App 只编排配置、连接与模块消息。

use std::collections::BTreeMap;
use std::path::PathBuf;

use aa_icons::IconName;
use aa_theme_iced::Theme;
use aa_ui_iced::{
    Button, IconButton, IconSize, MultiWorkspace, Scrollable, SidebarSide, Toast,
    WindowButtonLayout, WindowControl, resize_border, resize_task, toast_layer,
};
use aa_iced_devtools::{self as devtools};
use any2ui_contracts::{ProviderConfig, ProviderId, ProviderStatus, ToolInfo, ToolResult};
use any2ui_providers::{ProviderRuntime, connect};
use any2ui_storage::{ProviderCatalog, Store};
use iced::widget::{Space, Widget, button, column, container, row, rule, stack, text, text_input};
use iced::{Element, Length, Subscription, Task, window};
use serde_json::Value;

use crate::{add_dialog, chrome, sidebar};

#[derive(Clone)]
struct CallState {
    tool: String,
    args: String,
    result: Option<ToolResult>,
}

pub struct App {
    store: Store,
    catalog: ProviderCatalog,
    runtimes: BTreeMap<ProviderId, ProviderRuntime>,
    statuses: BTreeMap<ProviderId, ProviderStatus>,
    selected: Option<ProviderId>,
    workspace: MultiWorkspace<sidebar::ProviderSidebar, sidebar::EmptySidebar>,
    chrome: chrome::State,
    /// 主窗口 id（异步取一次），用于自绘边框的 resize 热区。
    window_id: Option<window::Id>,
    button_layout: WindowButtonLayout,
    add_dialog: Option<add_dialog::State>,
    call: Option<CallState>,
    toast: Option<Toast<Message>>,
    /// 开发者工具（F12 显式接入，独立窗口）。
    devtools: devtools::State,
    /// devtools 独立窗口的 id；`None` 表示未打开。
    devtools_window: Option<window::Id>,
    theme: Theme,
}

#[derive(Clone)]
pub enum Message {
    Chrome(chrome::Message),
    Sidebar(sidebar::Message),
    DragWindow,
    DragWindowReady(Option<window::Id>),
    WindowIdReady(Option<window::Id>),
    MainWindowOpened(window::Id),
    DevtoolsWindowOpened(window::Id),
    WindowClosed(window::Id),
    Resize(window::Direction),
    ToggleMaximize,
    WindowControl(WindowControl),
    AddDialog(add_dialog::Message),
    ProviderReady(ProviderId, Result<ProviderRuntime, String>),
    Reconnect(ProviderId),
    SelectTool(String),
    ArgsChanged(String),
    CallTool,
    ToolCalled(Result<ToolResult, String>),
    DismissToast,
    CopyToast(String),
    Devtools(devtools::Message),
    Noop,
}

const MAP_SIDEBAR_CONTROL: fn(WindowControl) -> sidebar::Message =
    |control| sidebar::Message::WindowControl(control);

async fn bootstrap(id: ProviderId, config: ProviderConfig) -> Result<ProviderRuntime, String> {
    let provider = connect(id.clone(), config.clone())
        .await
        .map_err(|e| e.to_string())?;
    let tools = provider.list_tools().await.map_err(|e| e.to_string())?;
    Ok(ProviderRuntime {
        provider,
        config,
        tools,
    })
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let path = Store::default_path().unwrap_or_else(|_| PathBuf::from("providers.json"));
        let store = Store::new(path);
        let catalog = store.load().unwrap_or_default();

        let mut statuses = BTreeMap::new();
        let tasks: Vec<Task<Message>> = catalog
            .providers
            .iter()
            .map(|(id, config)| {
                statuses.insert(id.clone(), ProviderStatus::Connecting);
                let id = id.clone();
                let config = config.clone();
                let id_for_msg = id.clone();
                Task::perform(bootstrap(id, config), move |result| {
                    Message::ProviderReady(id_for_msg.clone(), result)
                })
            })
            .collect();

        let selected = catalog.providers.keys().next().cloned();
        let mut tasks = tasks;
        // daemon 模式下必须显式创建主窗口；window::open 立即返回预留 id，
        // 直接用它作为主窗口 id（不再依赖 window::latest() 异步回填）。
        let (main_window_id, open_main) = window::open(window::Settings {
            size: iced::Size::new(1100.0, 760.0),
            // 自绘标题栏（aa_ui_iced::TitleBar）需要 CSD。
            decorations: false,
            ..Default::default()
        });
        tasks.push(open_main.map(Message::MainWindowOpened));
        (
            Self {
                store,
                catalog,
                runtimes: BTreeMap::new(),
                statuses,
                selected,
                workspace: MultiWorkspace::new(
                    sidebar::ProviderSidebar::default(),
                    sidebar::EmptySidebar,
                ),
                chrome: chrome::State::default(),
                window_id: Some(main_window_id),
                button_layout: WindowButtonLayout::read_from_system(),
                add_dialog: None,
                call: None,
                toast: None,
                devtools: devtools::State::default(),
                devtools_window: None,
                theme: Theme::dark(),
            },
            Task::batch(tasks),
        )
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            chrome::subscription(),
            window::close_events().map(Message::WindowClosed),
            // devtools 窗口打开时定时重新采集元素树，实时反映 UI 变化。
            devtools::subscription(self.devtools_window.is_some()).map(Message::Devtools),
        ])
    }

    /// daemon 要求按窗口给标题。
    pub fn title(&self, window_id: window::Id) -> String {
        if self.devtools_window == Some(window_id) {
            "any2ui DevTools".into()
        } else {
            "any2ui".into()
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Chrome(message) => self.update_chrome(message),
            Message::Sidebar(message) => self.update_sidebar(message),
            Message::DragWindow => match self.window_id {
                Some(id) => window::drag(id),
                None => Task::none(),
            },
            Message::DragWindowReady(id) => {
                self.chrome.pending_drag = id;
                Task::none()
            }
            Message::WindowIdReady(id) => {
                // 兼容旧引导：仅在主窗口 id 尚未确定时兜底。
                if self.window_id.is_none() {
                    self.window_id = id;
                }
                Task::none()
            }
            Message::MainWindowOpened(id) => {
                self.window_id = Some(id);
                Task::none()
            }
            Message::DevtoolsWindowOpened(id) => {
                self.devtools_window = Some(id);
                self.devtools.window = Some(id);
                devtools::capture().map(|e| Message::Devtools(devtools::Message::SnapshotReady(e)))
            }
            Message::WindowClosed(id) => {
                if self.devtools_window == Some(id) {
                    self.devtools_window = None;
                    Task::none()
                } else if self.window_id == Some(id) {
                    // daemon 不会在所有窗口关闭时自动退出。
                    iced::exit()
                } else {
                    Task::none()
                }
            }
            Message::Resize(direction) => match self.window_id {
                Some(id) => resize_task(id, direction),
                None => Task::none(),
            },
            Message::ToggleMaximize => match self.window_id {
                Some(id) => window::toggle_maximize(id),
                None => Task::none(),
            },
            Message::WindowControl(control) => match self.window_id {
                Some(id) => match control {
                    WindowControl::Minimize => window::minimize(id, true),
                    WindowControl::Maximize => window::toggle_maximize(id),
                    WindowControl::Close => window::close(id),
                },
                None => Task::none(),
            },
            Message::AddDialog(message) => self.update_add_dialog(message),
            Message::ProviderReady(id, result) => {
                match result {
                    Ok(runtime) => {
                        let count = runtime.tools.len();
                        self.statuses
                            .insert(id.clone(), ProviderStatus::Ready { tool_count: count });
                        self.runtimes.insert(id.clone(), runtime);
                        if self.selected.is_none() {
                            self.selected = Some(id);
                        }
                    }
                    Err(error) => {
                        self.statuses
                            .insert(id.clone(), ProviderStatus::Error(error.clone()));
                        self.toast = Some(Toast::error(format!("连接失败: {error}")));
                    }
                }
                Task::none()
            }
            Message::Reconnect(id) => self.reconnect_provider(id),
            Message::SelectTool(tool) => {
                let args = self
                    .selected
                    .as_ref()
                    .and_then(|id| self.runtimes.get(id))
                    .and_then(|runtime| runtime.tools.iter().find(|t| t.name == tool))
                    .map(initial_args)
                    .unwrap_or_else(|| "{}".into());
                self.call = Some(CallState {
                    tool,
                    args,
                    result: None,
                });
                Task::none()
            }
            Message::ArgsChanged(args) => {
                if let Some(call) = &mut self.call {
                    call.args = args;
                }
                Task::none()
            }
            Message::CallTool => {
                let (provider, tool, args) = match (&self.selected, &self.call) {
                    (Some(id), Some(call)) => match self.runtimes.get(id) {
                        Some(runtime) => (
                            runtime.provider.clone(),
                            call.tool.clone(),
                            call.args.clone(),
                        ),
                        None => return Task::none(),
                    },
                    _ => return Task::none(),
                };
                let arguments: Value = match serde_json::from_str(&args) {
                    Ok(value) => value,
                    Err(error) => {
                        self.toast = Some(Toast::error(format!("参数不是合法 JSON: {error}")));
                        return Task::none();
                    }
                };
                Task::perform(
                    async move {
                        provider
                            .call_tool(&tool, arguments)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::ToolCalled,
                )
            }
            Message::ToolCalled(result) => {
                match &result {
                    Ok(value) if value.is_error => {
                        self.toast = Some(Toast::error("工具返回失败".to_string()));
                    }
                    Err(error) => self.toast = Some(Toast::error(error.clone())),
                    _ => {}
                }
                if let Some(call) = &mut self.call {
                    call.result = result.ok();
                }
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::CopyToast(value) => iced::clipboard::write(value).map(|_| Message::Noop),
            Message::Devtools(message) => {
                devtools::update(&mut self.devtools, message).map(Message::Devtools)
            }
            Message::Noop => Task::none(),
        }
    }

    fn update_chrome(&mut self, message: chrome::Message) -> Task<Message> {
        use chrome::Message as M;
        match message {
            M::ToggleSidebar(side) => {
                self.workspace.toggle(side);
                Task::none()
            }
            M::SidebarResizeStart(side) => {
                self.chrome.resizing_sidebar = Some(side);
                Task::none()
            }
            M::SidebarResetWidth(side) => {
                self.workspace.set_sidebar_width(side, None);
                self.chrome.resizing_sidebar = None;
                Task::none()
            }
            M::CursorMoved(position, id) => {
                // 只认主窗口事件；devtools 窗口自己的鼠标移动不应影响侧栏/拖拽。
                if Some(id) != self.window_id {
                    return Task::none();
                }
                self.chrome.last_cursor = Some(position);
                // 拾取模式下把主窗口坐标转发给 devtools，驱动 capture + hit_test。
                let pick_task = if self.devtools.picking {
                    devtools::update(&mut self.devtools, devtools::Message::PickMove(position))
                        .map(Message::Devtools)
                } else {
                    Task::none()
                };
                if let Some(drag_window) = self.chrome.pending_drag.take() {
                    return Task::batch([window::drag(drag_window), pick_task]);
                }
                if let Some(side) = self.chrome.resizing_sidebar {
                    let width = match side {
                        SidebarSide::Left => position.x,
                        SidebarSide::Right => self.chrome.viewport.width - position.x,
                    };
                    self.workspace.set_sidebar_width(side, Some(width));
                }
                pick_task
            }
            M::MouseUp(id) => {
                if Some(id) != self.window_id {
                    return Task::none();
                }
                self.chrome.resizing_sidebar = None;
                self.chrome.pending_drag = None;
                Task::none()
            }
            M::Resized(size, id) => {
                if Some(id) != self.window_id {
                    return Task::none();
                }
                self.chrome.viewport = size;
                Task::none()
            }
            M::ToggleDevtools(id) => {
                // F12 只在主窗口触发。
                if Some(id) != self.window_id {
                    return Task::none();
                }
                // 只负责打开：关闭交给独立窗口的系统按钮（F12 不再切换）。
                if self.devtools_window.is_some() {
                    return Task::none();
                }
                let (id, open) = window::open(window::Settings {
                    // 宽 > 高，横竖比接近 Chrome DevTools 的停靠形态。
                    size: iced::Size::new(1000.0, 700.0),
                    // 独立窗口用系统装饰，不需要自绘标题栏/resize 热区。
                    decorations: true,
                    resizable: true,
                    ..Default::default()
                });
                self.devtools_window = Some(id);
                open.map(Message::DevtoolsWindowOpened)
            }
        }
    }

    fn update_sidebar(&mut self, message: sidebar::Message) -> Task<Message> {
        use sidebar::Message as S;
        match message {
            S::Toggle => self.update_chrome(chrome::Message::ToggleSidebar(SidebarSide::Left)),
            S::AddProvider => {
                self.add_dialog = Some(add_dialog::State::default());
                Task::none()
            }
            S::AddProviderKind(kind) => {
                self.add_dialog = Some(add_dialog::State::with_kind(kind));
                Task::none()
            }
            S::Select(id) => self.select_provider(id),
            S::Remove(id) => self.remove_provider(id),
            S::DragWindow => Task::done(Message::DragWindow),
            S::WindowControl(control) => self.update(Message::WindowControl(control)),
        }
    }

    fn select_provider(&mut self, id: ProviderId) -> Task<Message> {
        self.selected = Some(id);
        self.call = None;
        Task::none()
    }

    fn remove_provider(&mut self, id: ProviderId) -> Task<Message> {
        self.catalog.remove(&id);
        self.runtimes.remove(&id);
        self.statuses.remove(&id);
        if self.selected.as_ref() == Some(&id) {
            self.selected = self.catalog.providers.keys().next().cloned();
            self.call = None;
        }
        if let Err(error) = self.persist() {
            self.toast = Some(Toast::error(error));
        }
        Task::none()
    }

    fn reconnect_provider(&mut self, id: ProviderId) -> Task<Message> {
        let Some(config) = self.catalog.providers.get(&id).cloned() else {
            return Task::none();
        };
        self.statuses.insert(id.clone(), ProviderStatus::Connecting);
        self.runtimes.remove(&id);
        self.call = None;
        let id_for_msg = id.clone();
        Task::perform(bootstrap(id, config), move |result| {
            Message::ProviderReady(id_for_msg.clone(), result)
        })
    }

    fn update_add_dialog(&mut self, message: add_dialog::Message) -> Task<Message> {
        if let add_dialog::Message::PickJustfile = message {
            return Task::perform(
                rfd::AsyncFileDialog::new()
                    .set_title("选择 justfile")
                    .pick_file(),
                |handle| {
                    Message::AddDialog(add_dialog::Message::JustfilePicked(
                        handle.map(|h| h.path().to_string_lossy().into_owned()),
                    ))
                },
            );
        }

        match message {
            add_dialog::Message::Dismiss => {
                // Zed DismissDecision 同款：未保存的表单不允许被遮罩/× 误关。
                if let Some(dialog) = &self.add_dialog {
                    if dialog.is_dirty() {
                        self.toast = Some(aa_ui_iced::Toast::new(
                            "表单尚未保存，请点「取消」关闭".to_string(),
                        ));
                        return Task::none();
                    }
                }
                self.add_dialog = None;
                return Task::none();
            }
            add_dialog::Message::Cancel => {
                self.add_dialog = None;
                return Task::none();
            }
            add_dialog::Message::Submit => {
                let Some(dialog) = self.add_dialog.clone() else {
                    return Task::none();
                };
                let config = match dialog.config() {
                    Ok(config) => config,
                    Err(error) => {
                        if let Some(state) = &mut self.add_dialog {
                            state.error = Some(error);
                        }
                        return Task::none();
                    }
                };
                let id = make_id(config.name(), &self.catalog.providers);
                self.catalog.insert(id.clone(), config.clone());
                self.statuses.insert(id.clone(), ProviderStatus::Connecting);
                self.selected = Some(id.clone());
                self.add_dialog = None;
                if let Err(error) = self.persist() {
                    self.toast = Some(Toast::error(error));
                }
                let id_for_msg = id.clone();
                return Task::perform(bootstrap(id, config), move |result| {
                    Message::ProviderReady(id_for_msg.clone(), result)
                });
            }
            other => {
                if let Some(dialog) = &mut self.add_dialog {
                    dialog.update(other);
                }
            }
        }
        Task::none()
    }

    fn persist(&self) -> Result<(), String> {
        self.store.save(&self.catalog).map_err(|e| e.to_string())
    }

    fn sidebar_entries(&self) -> Vec<sidebar::Entry> {
        self.catalog
            .providers
            .iter()
            .map(|(id, config)| sidebar::Entry {
                id: id.clone(),
                name: config.name().to_string(),
                kind: config.kind().label().to_string(),
                status: self
                    .statuses
                    .get(id)
                    .map(ProviderStatus::label)
                    .unwrap_or_else(|| ProviderStatus::Idle.label()),
                selected: self.selected.as_ref() == Some(id),
            })
            .collect()
    }

    pub fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        // devtools 独立窗口：只渲染 Elements 面板；用 window_view 包一层
        // NoInspect，让 capture() 不会把面板自身元素采进列表。
        if self.devtools_window == Some(window_id) {
            return devtools::window_view(&self.devtools, &self.theme).boxed().map(Message::Devtools).boxed();
        }

        let colors = self.theme.colors();

        // 侧边栏关闭时，切换按钮回到标题栏；打开时由 sidebar header 画。
        let mut left_slots: Vec<Element<'_, Message>> = Vec::new();
        if !self.workspace.is_open(SidebarSide::Left) {
            left_slots.push(
                IconButton::new(
                    IconName::ThreadsSidebarLeftClosed,
                    Some(Message::Chrome(chrome::Message::ToggleSidebar(
                        SidebarSide::Left,
                    ))),
                )
                .icon_size(IconSize::Small)
                .into_element(&self.theme),
            );
            left_slots.push(Space::new().width(4.0).boxed());
        }
        left_slots.push(text("any2ui").size(13).color(colors.text).boxed());

        let mut title_bar = aa_ui_iced::TitleBar::new(&self.theme)
            .window_controls(true)
            .hide_left_controls(self.workspace.is_open(SidebarSide::Left))
            .button_layout(self.button_layout)
            .on_drag(Message::DragWindow)
            .on_double_click(Message::ToggleMaximize)
            .on_window_control(Message::WindowControl);
        for slot in left_slots {
            title_bar = title_bar.left(slot);
        }
        let title_bar = title_bar.into_element();

        let entries = self.sidebar_entries();
        let sidebars = self.workspace.sidebar_views(
            &entries,
            &(),
            &self.theme,
            &self.button_layout,
            Message::Sidebar,
            |_| Message::Noop,
            Some(&MAP_SIDEBAR_CONTROL),
            None,
            false,
        );

        let main = column![
            title_bar,
            rule::horizontal(1)
                .style(move |_| iced::widget::rule::Style {
                    color: colors.border,
                    radius: 0.into(),
                    fill_mode: iced::widget::rule::FillMode::Full,
                    snap: true,
                })
                .boxed(),
            container(self.main_view())
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(16),
        ];

        let mut base = row![].height(Length::Fill);
        if let Some(left) = sidebars.left {
            base = base.push(left);
        }
        base = base.push(main.boxed());

        let mut layers: Vec<Element<'_, Message>> = vec![base.boxed()];
        layers.push(
            chrome::view_handles(
                self.workspace.sidebar_width(SidebarSide::Left),
                self.workspace.is_open(SidebarSide::Left),
                |side| Message::Chrome(chrome::Message::SidebarResizeStart(side)),
                |side| Message::Chrome(chrome::Message::SidebarResetWidth(side)),
            )
            .boxed(),
        );
        if let Some(dialog) = &self.add_dialog {
            layers.push(
                add_dialog::view(dialog, &self.theme)
                    .map(Message::AddDialog)
                    .boxed(),
            );
        }
        layers.push(
            toast_layer(
                &self.theme,
                self.toast.as_ref(),
                Message::DismissToast,
                |_| Message::Noop,
                Message::CopyToast,
            )
            .boxed(),
        );
        // 开发者工具：面板在独立窗口；主窗口只保留高亮 overlay（拾取模式下吞鼠标）。
        if self.devtools_window.is_some() || self.devtools.selected.is_some() {
            layers.push(devtools::overlay(&self.devtools).boxed().map(Message::Devtools).boxed());
        }

        // 最上层：自绘窗口边/角缩放热区，保证任何浮层都不会挡住边框。
        if let Some(window_id) = self.window_id {
            layers.push(resize_border(window_id, |_, dir| Message::Resize(dir)).boxed());
        }

        stack(layers)
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    }

    fn main_view(&self) -> Element<'_, Message> {
        let colors = self.theme.colors();
        let Some(id) = &self.selected else {
            return container(
                column![
                    text("欢迎使用 any2ui").size(22).color(colors.text).boxed(),
                    text("打开左侧栏，点 + 添加 MCP server 或 justfile；工具会集中在这里，供人直接操作。")
                        .size(13)
                        .color(colors.text_muted)
                        .boxed(),
                ]
                .spacing(12),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .boxed();
        };

        let Some(config) = self.catalog.providers.get(id) else {
            return text("提供商已不存在").boxed();
        };

        let status = self
            .statuses
            .get(id)
            .cloned()
            .unwrap_or(ProviderStatus::Idle);
        let mut rows: Vec<Element<'_, Message>> = vec![
            text(config.name()).size(22).color(colors.text).boxed(),
            text(format!("{} · {}", config.kind().label(), status.label()))
                .size(12)
                .color(colors.text_muted)
                .boxed(),
            text(config_detail(config))
                .size(12)
                .color(colors.text_muted)
                .boxed(),
        ];

        if let ProviderStatus::Error(error) = &status {
            rows.push(
                text(error.clone())
                    .size(13)
                    .color(colors.status.error)
                    .boxed(),
            );
        }

        rows.push(
            row![
                Button::new("重新连接", Some(Message::Reconnect(id.clone())))
                    .into_element(&self.theme)
            ]
            .spacing(8)
            .boxed(),
        );

        match self.runtimes.get(id) {
            None => rows.push(text("正在连接…").size(13).color(colors.text_muted).boxed()),
            Some(runtime) => {
                rows.push(
                    text(format!("工具 ({})", runtime.tools.len()))
                        .size(16)
                        .color(colors.text)
                        .boxed(),
                );
                for tool in &runtime.tools {
                    rows.push(tool_row(tool, &self.theme));
                }
                if let Some(call) = &self.call {
                    rows.extend([
                        text(format!("调用 {}", call.tool))
                            .size(16)
                            .color(colors.text)
                            .boxed(),
                        text("参数 (JSON)")
                            .size(12)
                            .color(colors.text_muted)
                            .boxed(),
                        text_input("{}", &call.args)
                            .on_input(Message::ArgsChanged)
                            .padding(8)
                            .font(aa_ui_iced::buffer_font())
                            .boxed(),
                        Button::new("执行", Some(Message::CallTool)).into_element(&self.theme),
                    ]);
                    if let Some(result) = &call.result {
                        rows.push(
                            text(if result.is_error { "失败" } else { "结果" })
                                .size(13)
                                .color(if result.is_error {
                                    colors.status.error
                                } else {
                                    colors.status.success
                                })
                                .boxed(),
                        );
                        rows.push(
                            text(pretty_json(&result.content))
                                .size(12)
                                .color(colors.text)
                                .font(aa_ui_iced::buffer_font())
                                .boxed(),
                        );
                    }
                }
            }
        }

        Scrollable::new(column(rows).boxed())
            .into_element(&self.theme)
            .boxed()
    }
}

fn tool_row<'a>(tool: &'a ToolInfo, theme: &'a Theme) -> Element<'a, Message> {
    let colors = theme.colors();
    button(
        column![
            text(&tool.name).size(14).color(colors.text),
            text(tool.description.as_deref().unwrap_or(""))
                .size(11)
                .color(colors.text_muted),
        ]
        .spacing(2),
    )
    .on_press(Message::SelectTool(tool.name.clone()))
    .width(Length::Fill)
    .padding([8, 10])
    .boxed()
}

fn config_detail(config: &ProviderConfig) -> String {
    match config {
        ProviderConfig::Mcp {
            command, args, cwd, ..
        } => {
            let mut detail = format!("{command} {}", args.join(" "));
            if let Some(cwd) = cwd {
                detail.push_str(&format!("  (cwd: {})", cwd.display()));
            }
            detail
        }
        ProviderConfig::Justfile { justfile, .. } => justfile.display().to_string(),
    }
}

fn initial_args(tool: &ToolInfo) -> String {
    let mut args = serde_json::Map::new();
    if let Some(properties) = tool
        .input_schema
        .get("properties")
        .and_then(Value::as_object)
    {
        for (name, schema) in properties {
            if let Some(default) = schema.get("default") {
                args.insert(name.clone(), default.clone());
            }
        }
    }
    serde_json::to_string_pretty(&Value::Object(args)).unwrap_or_else(|_| "{}".into())
}

fn pretty_json(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn make_id(name: &str, existing: &BTreeMap<ProviderId, ProviderConfig>) -> ProviderId {
    let base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "provider" } else { base };

    let mut id = base.to_string();
    let mut seq = 2;
    while existing.contains_key(&id) {
        id = format!("{base}-{seq}");
        seq += 1;
    }
    id
}
