//! 应用状态机：App 持有配置目录与运行时连接，Message 按模块分组，update 只做转发/编排。

use std::collections::BTreeMap;
use std::path::PathBuf;

use aa_theme_iced::Theme;
use aa_ui_iced::{Button, Scrollable, Toast, WindowControl, toast_layer};
use any2ui_contracts::{ProviderConfig, ProviderId, ProviderStatus, ToolInfo, ToolResult};
use any2ui_providers::{ProviderRuntime, connect};
use any2ui_storage::{ProviderCatalog, Store};
use iced::widget::{Widget, button, column, container, row, rule, stack, text, text_input};
use iced::{Element, Length, Task, window};
use serde_json::Value;

use crate::add_dialog;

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
    add_dialog: Option<add_dialog::State>,
    call: Option<CallState>,
    toast: Option<Toast<Message>>,
    theme: Theme,
}

#[derive(Clone)]
pub enum Message {
    OpenAddDialog,
    AddDialog(add_dialog::Message),
    ProviderReady(ProviderId, Result<ProviderRuntime, String>),
    Select(ProviderId),
    Reconnect(ProviderId),
    Remove(ProviderId),
    SelectTool(String),
    ArgsChanged(String),
    CallTool,
    ToolCalled(Result<ToolResult, String>),
    DismissToast,
    CopyToast(String),
    DragWindow,
    ToggleMaximize,
    WindowControl(WindowControl),
    Noop,
}

/// iced 没有「主窗口」常量：窗口动作都要 id，异步问一次再串上。
fn window_task<T: Send + 'static>(
    action: impl Fn(window::Id) -> Task<T> + Send + 'static,
) -> Task<T> {
    window::latest().then(move |id| match id {
        Some(id) => action(id),
        None => Task::none(),
    })
}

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
        (
            Self {
                store,
                catalog,
                runtimes: BTreeMap::new(),
                statuses,
                selected,
                add_dialog: None,
                call: None,
                toast: None,
                theme: Theme::dark(),
            },
            Task::batch(tasks),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenAddDialog => {
                self.add_dialog = Some(add_dialog::State::default());
                Task::none()
            }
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
            Message::Select(id) => {
                self.selected = Some(id);
                self.call = None;
                Task::none()
            }
            Message::Reconnect(id) => {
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
            Message::Remove(id) => {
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
            Message::DragWindow => window_task(window::drag),
            Message::ToggleMaximize => window_task(window::toggle_maximize),
            Message::WindowControl(control) => window_task(move |id| match control {
                WindowControl::Minimize => window::minimize(id, true),
                WindowControl::Maximize => window::toggle_maximize(id),
                WindowControl::Close => window::close(id),
            }),
            Message::Noop => Task::none(),
            Message::CopyToast(value) => iced::clipboard::write(value).map(|_| Message::Noop),
        }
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

    pub fn view(&self) -> Element<'_, Message> {
        let colors = self.theme.colors();

        // aa-stack 的平台标题栏：可拖拽、双击最大化、自绘窗口按钮。
        let header = aa_ui_iced::TitleBar::new(&self.theme)
            .window_controls(true)
            .left(text("any2ui").size(13).color(colors.text).boxed())
            .center(
                text("统一的工具面板 · MCP / justfile")
                    .size(12)
                    .color(colors.text_muted)
                    .boxed(),
            )
            .right(
                Button::new("添加提供商", Some(Message::OpenAddDialog)).into_element(&self.theme),
            )
            .on_drag(Message::DragWindow)
            .on_double_click(Message::ToggleMaximize)
            .on_window_control(Message::WindowControl)
            .into_element();

        let body = row![
            container(self.sidebar_view())
                .width(260)
                .height(Length::Fill)
                .padding(10),
            rule::vertical(1)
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

        let base = column![
            header,
            rule::horizontal(1)
                .style(move |_| iced::widget::rule::Style {
                    color: colors.border,
                    radius: 0.into(),
                    fill_mode: iced::widget::rule::FillMode::Full,
                    snap: true,
                })
                .boxed(),
            body,
        ];

        let mut layers: Vec<Element<'_, Message>> = vec![base.boxed()];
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

        stack(layers).boxed()
    }

    fn sidebar_view(&self) -> Element<'_, Message> {
        let colors = self.theme.colors();
        let mut rows: Vec<Element<'_, Message>> = Vec::new();

        if self.catalog.providers.is_empty() {
            rows.push(
                text("还没有提供商，点右上角添加")
                    .size(12)
                    .color(colors.text_muted)
                    .boxed(),
            );
        }

        for (id, config) in &self.catalog.providers {
            let selected = self.selected.as_ref() == Some(id);
            let status = self
                .statuses
                .get(id)
                .map(ProviderStatus::label)
                .unwrap_or_else(|| ProviderStatus::Idle.label());
            rows.push(
                row![
                    button(
                        column![
                            text(config.name()).size(14).color(if selected {
                                colors.text_accent
                            } else {
                                colors.text
                            }),
                            text(format!("{} · {}", config.kind().label(), status))
                                .size(11)
                                .color(colors.text_muted),
                        ]
                        .spacing(2)
                    )
                    .on_press(Message::Select(id.clone()))
                    .width(Length::Fill)
                    .padding([8, 10]),
                    button(text("×").size(14).color(colors.text_muted))
                        .on_press(Message::Remove(id.clone()))
                        .padding([6, 10]),
                ]
                .spacing(2)
                .boxed(),
            );
        }

        Scrollable::new(column(rows).boxed())
            .into_element(&self.theme)
            .boxed()
    }

    fn main_view(&self) -> Element<'_, Message> {
        let colors = self.theme.colors();
        let Some(id) = &self.selected else {
            return container(
                column![
                    text("欢迎使用 any2ui").size(22).color(colors.text).boxed(),
                    text("添加 MCP server 或 justfile，所有工具会集中在这里，供人直接操作。")
                        .size(13)
                        .color(colors.text_muted)
                        .boxed(),
                    Button::new("添加第一个提供商", Some(Message::OpenAddDialog))
                        .into_element(&self.theme),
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
