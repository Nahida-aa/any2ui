//! 侧边栏 header（对齐 aacode）：窗口按钮组 + 开合按钮 + Fill + 操作按钮。
//! 整条可拖拽/双击最大化；里面的按钮自己吃掉按下，不会顺带拖窗口。

use aa_theme_iced::Theme as AppTheme;
use aa_ui_iced::{WindowButtonLayout, WindowControl, controls_group_with_padding};
use iced::widget::{Space, Widget, row};
use iced::{Alignment, Element, Length, Padding};

const CONTROL_INNER_PADDING: f32 = 8.0;

#[allow(clippy::too_many_arguments)]
/// `map_window_control` 是可选的：
/// - `None` 表示这一侧不画窗口按钮组。全屏/最大化时按钮本就不显示，
///   右侧栏也不需要；即使传了 `Some`，`button_layout` 那一侧全为空时
///   `controls_group_with_padding` 同样会返回 `None`。
/// - `Some` 是父级注入的「组件消息 → 应用消息」翻译函数，避免侧栏
///   反向依赖宿主的消息类型。
pub fn view<'a, Message: Clone + 'a + 'static>(
    theme: &'a AppTheme,
    button_layout: &WindowButtonLayout,
    map_window_control: Option<&'a dyn Fn(WindowControl) -> Message>,
    leading: Vec<Element<'a, Message>>,
    trailing: Vec<Element<'a, Message>>,
    // 拖拽/双击是「占据顶栏那一条」的行为，由 sidebar::view 就地构造消息。
    // iced 的 Widget 拿不到 Window，窗口操作只能由 App 的 update 执行 ——
    // 这与 gpui 的 drag_region(window.zoom_window()) 不同。
    on_drag: Message,
    on_double_click: Message,
) -> Element<'a, Message> {
    let padding = Padding {
        left: aa_ui_iced::CAPTION_GROUP_PADDING,
        right: CONTROL_INNER_PADDING,
        ..Padding::ZERO
    };
    // 左侧栏让出标题栏的左侧窗口按钮；没有按钮组就不留内边距。
    let controls = map_window_control
        .and_then(|map| controls_group_with_padding(theme, &button_layout.left, map, padding));

    let mut header = row![]
        .spacing(4.0)
        .align_y(Alignment::Center)
        .height(aa_ui_iced::platform_title_bar_height(16.0))
        .padding(Padding {
            left: if controls.is_some() { 0.0 } else { 4.0 },
            right: 4.0,
            ..Padding::ZERO
        });

    if let Some(controls) = controls {
        header = header.push(controls);
    }
    for element in leading {
        header = header.push(element);
    }
    header = header.push(Space::new().width(Length::Fill).boxed());
    for element in trailing {
        header = header.push(element);
    }

    // 侧栏占据窗口最上面那一条，复用与 TitleBar 相同的拖拽/双击行为。
    let drag = || on_drag.clone();
    let double_click = || on_double_click.clone();
    aa_ui_iced::title_bar_behavior(
        header,
        Some(&drag as &dyn Fn() -> Message),
        Some(&double_click as &dyn Fn() -> Message),
    )
}
