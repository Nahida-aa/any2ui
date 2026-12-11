//! 「添加提供商」弹窗：先选类型（MCP / justfile），再填对应字段。
//! 用 aa_ui_iced 的 `Dialog`（遮罩/居中外壳）+ `Modal`（内容骨架）搭成，
//! 组件自带消息，宿主用 `Element::map(Message::AddDialog)` 提升即可。

use std::collections::BTreeMap;
use std::path::PathBuf;

use aa_theme_iced::Theme;
use aa_ui_iced::{
    Button, Dialog, Modal, ModalFooter, ModalHeader, Section, SettingsInputField, Tab, TabBar,
};
use any2ui_contracts::{ProviderConfig, ProviderKind};
use iced::Element;
use iced::widget::{Widget, column, row, text};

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
    /// 遮罩/× 触发：未保存时不关闭（等价 Zed DismissDecision::Dismiss(false)）。
    Dismiss,
    Cancel,
    /// 对话框内容区点击吞事件用（宿主忽略）。
    Noop,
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

    /// 表单是否已填写（用于点遮罩/× 时拦截，避免误丢）。
    pub fn is_dirty(&self) -> bool {
        !self.name.trim().is_empty()
            || !self.command.trim().is_empty()
            || !self.args.trim().is_empty()
            || !self.justfile.trim().is_empty()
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
            | Message::Dismiss
            | Message::Cancel
            | Message::Noop => {}
        }
    }
}

pub fn view<'a>(state: &'a State, theme: &'a Theme) -> Element<'a, Message> {
    let colors = theme.colors();

    // 类型选择本质是「两个 tab + 随类型切换的表单面板」。
    // TabBar 是纯标签条（Zed 式），面板在下面由调用方自己放。
    let kind_tabs = vec![
        Tab::new(ProviderKind::Mcp, ProviderKind::Mcp.label()),
        Tab::new(ProviderKind::Justfile, ProviderKind::Justfile.label()),
    ];
    let kind_bar = TabBar::new(kind_tabs, state.kind, Message::ChooseKind).into_element(theme);

    let mut fields: Vec<Element<'a, Message>> = vec![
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

    let header = ModalHeader::new("添加提供商")
        .description("把 MCP server 或 justfile 的能力接入统一工具面板")
        .on_dismiss(Message::Dismiss)
        .into_element(theme);

    // 面板不由 TabBar 绑定：标签条在上，表单字段在下，切换时由 state.kind 决定渲染什么。
    let section_body = column![kind_bar, column(fields).spacing(10)]
        .spacing(12)
        .boxed();
    let section = Section::new(section_body).into_element(theme);

    let footer = ModalFooter::new()
        .end(Button::new("取消", Some(Message::Cancel)).into_element(theme))
        .end(Button::new("添加", Some(Message::Submit)).into_element(theme))
        .into_element(theme);

    let modal = Modal::new()
        .header(header)
        .section(section)
        .footer(footer)
        .into_element(theme);

    // Dialog 外壳负责遮罩/居中/点击外部关闭；内容用 Modal 骨架。
    Dialog::new(modal)
        .on_close(Message::Dismiss)
        .on_content_press(Message::Noop)
        .into_element(theme)
}
