//! 左侧提供商侧边栏（aacode 同款机制）：窗口壳管开合/宽度，这里只管渲染与消息。
//! 加号按钮放在 header 的 trailing 槽 —— 侧边栏打开时才可见。

use aa_icons::IconName;
use aa_theme_iced::Theme as AppTheme;
use aa_ui_iced::{
    Divider, EmptyState, IconButton, IconButtonStyle, IconSize, Scrollable, Sidebar,
    WindowButtonLayout, WindowControl,
};
use any2ui_contracts::{ProviderId, ProviderKind};
use iced::widget::{Widget, button, column, container, row, text};
use iced::{Element, Length};

use crate::sidebar_header;

pub const MIN_WIDTH: f32 = 200.0;
pub const MAX_WIDTH: f32 = 480.0;

/// 每帧从宿主配置/状态派生，不在组件里缓存。
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: ProviderId,
    pub name: String,
    pub kind: String,
    pub status: String,
    pub selected: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    Toggle,
    AddProvider,
    AddProviderKind(ProviderKind),
    Select(ProviderId),
    Remove(ProviderId),
    DragWindow,
    WindowControl(WindowControl),
}

#[derive(Debug)]
pub struct ProviderSidebar {
    width: f32,
    default_width: f32,
}

impl Default for ProviderSidebar {
    fn default() -> Self {
        Self {
            width: 260.0,
            default_width: 260.0,
        }
    }
}

/// `map_window_control` 为 `None` 时不画窗口按钮组（全屏/无按钮布局），
/// `Some` 时由父级提供组件消息到应用消息的映射，侧栏不感知宿主 Message 类型。
pub fn view<'a>(
    _state: &'a ProviderSidebar,
    entries: &[Entry],
    theme: &'a AppTheme,
    button_layout: &'a WindowButtonLayout,
    map_window_control: Option<&'a dyn Fn(WindowControl) -> Message>,
) -> Element<'a, Message> {
    let colors = theme.colors();

    // 打开状态下：左侧是「收起侧栏」按钮，右侧是「加号 = 添加提供商」。
    let leading = vec![
        IconButton::new(IconName::ThreadsSidebarLeftOpen, Some(Message::Toggle))
            .icon_size(IconSize::Small)
            .into_element(theme),
    ];
    let trailing = vec![
        IconButton::new(IconName::Plus, Some(Message::AddProvider))
            .icon_size(IconSize::Small)
            .style(IconButtonStyle::Element)
            .into_element(theme),
    ];
    let header = sidebar_header::view(
        theme,
        button_layout,
        map_window_control,
        leading,
        trailing,
        // sidebar::view 就地决定拖拽/双击的消息，不再由 app.rs 层层传入。
        // WindowControl::Maximize 在 App::update 里映射为 toggle_maximize（切换，非单向）。
        Message::DragWindow,
        Message::WindowControl(WindowControl::Maximize),
    );

    let header_rule = Divider::horizontal()
        .color(colors.border)
        .into_element::<Message>(theme);

    let body: Element<'a, Message> = if entries.is_empty() {
        // 与 aacode 的线程侧栏一致：空状态整体上下左右居中，文案 + 按钮。
        // any2ui 正好有两种提供商类型，就用两个按钮分别预选弹窗类型。
        EmptyState::new("还没有提供商。添加一个 MCP server 或 justfile，把散落的工具集中到这里。")
            .action("MCP Server", Message::AddProviderKind(ProviderKind::Mcp))
            .action("justfile", Message::AddProviderKind(ProviderKind::Justfile))
            .into_element(theme)
    } else {
        let mut rows: Vec<Element<'a, Message>> = Vec::new();
        for entry in entries {
            rows.push(
                row![
                    button(
                        column![
                            text(entry.name.clone()).size(14).color(if entry.selected {
                                colors.text_accent
                            } else {
                                colors.text
                            }),
                            text(format!("{} · {}", entry.kind, entry.status))
                                .size(11)
                                .color(colors.text_muted),
                        ]
                        .spacing(2)
                    )
                    .on_press(Message::Select(entry.id.clone()))
                    .width(iced::Length::Fill)
                    .padding([8, 10]),
                    button(text("×").size(14).color(colors.text_muted))
                        .on_press(Message::Remove(entry.id.clone()))
                        .padding([6, 10]),
                ]
                .spacing(2)
                .boxed(),
            );
        }
        Scrollable::new(column(rows).boxed())
            .into_element(theme)
            .boxed()
    };

    // 侧栏占满窗口全高（含 header），背景贯穿；默认与标题栏同色，
    // 让侧栏 header 和主区标题栏看起来是一条连续的顶栏。
    // 靠主区一侧画 1px 竖线（Zed `border_r_1`）；iced 的 Border 四面同宽，
    // 所以用 Divider 当兄弟节点。resize 手柄是 Stack overlay、不占布局（见 chrome.rs）。
    let panel = container(column![header, header_rule, body].spacing(0))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(colors.title_bar_background.into()),
            ..container::Style::default()
        });
    let separator = Divider::vertical()
        .color(colors.border)
        .into_element::<Message>(theme);

    row![panel, separator].boxed()
}

impl Sidebar for ProviderSidebar {
    type Message = Message;
    type ViewData = Vec<Entry>;

    fn header_height(&self) -> f32 {
        aa_ui_iced::platform_title_bar_height(16.0)
    }

    fn view<'a>(
        &'a self,
        entries: &Self::ViewData,
        theme: &'a AppTheme,
        button_layout: &'a WindowButtonLayout,
        map_window_control: Option<&'a dyn Fn(WindowControl) -> Self::Message>,
        _disable_tooltips: bool,
    ) -> Element<'a, Self::Message> {
        view(self, entries, theme, button_layout, map_window_control)
    }

    fn width(&self) -> f32 {
        self.width
    }

    fn set_width(&mut self, width: Option<f32>) {
        self.width = width
            .unwrap_or(self.default_width)
            .clamp(MIN_WIDTH, MAX_WIDTH);
    }
}

/// `MultiWorkspace<L, R>` 需要一个右侧栏类型；永远关闭，不渲染。
#[derive(Debug, Default)]
pub struct EmptySidebar;

impl Sidebar for EmptySidebar {
    type Message = ();
    type ViewData = ();

    fn header_height(&self) -> f32 {
        0.0
    }

    fn view<'a>(
        &'a self,
        _data: &(),
        _theme: &'a AppTheme,
        _button_layout: &'a WindowButtonLayout,
        _map_window_control: Option<&'a dyn Fn(WindowControl) -> Self::Message>,
        _disable_tooltips: bool,
    ) -> Element<'a, Self::Message> {
        text("").boxed()
    }

    fn width(&self) -> f32 {
        0.0
    }

    fn set_width(&mut self, _width: Option<f32>) {}
}
