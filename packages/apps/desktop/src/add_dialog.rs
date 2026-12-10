//! 「添加提供商」弹窗：先选类型（MCP / justfile），再填对应字段。
//! 组件自带消息，宿主用 `Element::map(Message::AddDialog)` 提升即可。

use std::collections::BTreeMap;
use std::path::PathBuf;

use aa_theme_iced::Theme;
use aa_ui_iced::{Button, SettingsInputField};
use any2ui_contracts::{ProviderConfig, ProviderKind};
use iced::widget::{Widget, column, container, row, rule, text};
use iced::{Element, Length};

#[derive(Clone, Debug)]
pub enum Message {
    ChooseKind(ProviderKind),
    NameChanged(String),
    CommandChanged(String),
    ArgsChanged(String),
    CwdChanged(String),
    EnvChanged(String),
    JustfileChanged(String),
    PickJustfile,
    JustfilePicked(Option<String>),
    Submit,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct State {
    pub kind: ProviderKind,
    pub name: String,
    pub command: String,
    pub args: String,
    pub cwd: String,
    pub env: String,
    pub justfile: String,
    pub error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            kind: ProviderKind::Mcp,
            name: String::new(),
            command: String::new(),
            args: String::new(),
            cwd: String::new(),
            env: String::new(),
            justfile: String::new(),
            error: None,
        }
    }
}

impl State {
    /// 从空状态按钮进入时预选提供商类型。
    pub fn with_kind(kind: ProviderKind) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// 表单 → 持久化配置；解析失败时把错误留在 `error` 字段里。
    pub fn config(&self) -> Result<ProviderConfig, String> {
        let config = match self.kind {
            ProviderKind::Mcp => {
                let args: Vec<String> = self.args.split_whitespace().map(str::to_string).collect();
                let cwd = if self.cwd.trim().is_empty() {
                    None
                } else {
                    Some(PathBuf::from(self.cwd.trim()))
                };
                let mut env = BTreeMap::new();
                for line in self.env.lines() {
                    let line = line.trim();
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    match line.split_once('=') {
                        Some((key, value)) if !key.trim().is_empty() => {
                            env.insert(key.trim().to_string(), value.trim().to_string());
                        }
                        _ => return Err(format!("环境变量格式应为 KEY=value: {line}")),
                    }
                }
                ProviderConfig::Mcp {
                    name: self.name.trim().to_string(),
                    command: self.command.trim().to_string(),
                    args,
                    cwd,
                    env,
                }
            }
            ProviderKind::Justfile => ProviderConfig::Justfile {
                name: self.name.trim().to_string(),
                justfile: PathBuf::from(self.justfile.trim()),
            },
        };
        config.validate()?;
        Ok(config)
    }

    pub fn update(&mut self, message: Message) {
        self.error = None;
        match message {
            Message::ChooseKind(kind) => self.kind = kind,
            Message::NameChanged(value) => self.name = value,
            Message::CommandChanged(value) => self.command = value,
            Message::ArgsChanged(value) => self.args = value,
            Message::CwdChanged(value) => self.cwd = value,
            Message::EnvChanged(value) => self.env = value,
            Message::JustfileChanged(value) => self.justfile = value,
            Message::JustfilePicked(Some(path)) => self.justfile = path,
            Message::JustfilePicked(None)
            | Message::PickJustfile
            | Message::Submit
            | Message::Cancel => {}
        }
    }
}

pub fn view<'a>(state: &'a State, theme: &'a Theme) -> Element<'a, Message> {
    let colors = theme.colors();

    let kind_selector = row![
        aa_ui_iced::Button::new("MCP", Some(Message::ChooseKind(ProviderKind::Mcp)))
            .selected(state.kind == ProviderKind::Mcp)
            .into_element(theme),
        aa_ui_iced::Button::new(
            "justfile",
            Some(Message::ChooseKind(ProviderKind::Justfile))
        )
        .selected(state.kind == ProviderKind::Justfile)
        .into_element(theme),
    ]
    .spacing(8);

    let mut fields: Vec<Element<'a, Message>> = vec![
        text("类型").color(colors.text_muted).size(12).boxed(),
        kind_selector.boxed(),
        text("名称").color(colors.text_muted).size(12).boxed(),
        SettingsInputField::new(&state.name, "例如: 内部工具箱", Message::NameChanged)
            .into_element(theme),
    ];

    fields.extend(match state.kind {
        ProviderKind::Mcp => vec![
            text("命令").color(colors.text_muted).size(12).boxed(),
            SettingsInputField::new(&state.command, "例如: npx", Message::CommandChanged)
                .into_element(theme),
            text("参数（空格分隔）")
                .color(colors.text_muted)
                .size(12)
                .boxed(),
            SettingsInputField::new(
                &state.args,
                "-y @modelcontextprotocol/server-filesystem /tmp",
                Message::ArgsChanged,
            )
            .into_element(theme),
            text("工作目录（可选）")
                .color(colors.text_muted)
                .size(12)
                .boxed(),
            SettingsInputField::new(&state.cwd, "留空则继承应用目录", Message::CwdChanged)
                .into_element(theme),
            text("环境变量（每行 KEY=value）")
                .color(colors.text_muted)
                .size(12)
                .boxed(),
            SettingsInputField::new(&state.env, "API_KEY=xxx", Message::EnvChanged)
                .into_element(theme),
        ],
        ProviderKind::Justfile => vec![
            text("justfile 路径")
                .color(colors.text_muted)
                .size(12)
                .boxed(),
            row![
                SettingsInputField::new(
                    &state.justfile,
                    "/path/to/project/justfile",
                    Message::JustfileChanged,
                )
                .into_element(theme),
                Button::new("选择…", Some(Message::PickJustfile)).into_element(theme),
            ]
            .spacing(8)
            .boxed(),
        ],
    });

    if let Some(error) = &state.error {
        fields.push(text(error).color(colors.status.error).size(13).boxed());
    }

    let footer = row![
        Button::new("取消", Some(Message::Cancel)).into_element(theme),
        Button::new("添加", Some(Message::Submit)).into_element(theme),
    ]
    .spacing(8);

    let card = container(
        column![
            text("添加提供商").size(18).color(colors.text).boxed(),
            rule::horizontal(1)
                .style(move |_| iced::widget::rule::Style {
                    color: colors.border,
                    radius: 0.into(),
                    fill_mode: iced::widget::rule::FillMode::Full,
                    snap: true,
                })
                .boxed(),
            column(fields).boxed(),
            footer.boxed(),
        ]
        .spacing(14)
        .padding(20),
    )
    .width(460)
    .style(move |_| container::Style {
        background: Some(colors.element_background.into()),
        border: iced::Border {
            color: colors.border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    });

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55).into()),
            ..Default::default()
        })
        .boxed()
}
