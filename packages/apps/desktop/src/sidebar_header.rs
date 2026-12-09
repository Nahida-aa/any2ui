//! 侧边栏 header（对齐 aacode）：窗口按钮组 + 开合按钮 + Fill + 操作按钮。
//! 整条可拖拽/双击最大化；里面的按钮自己吃掉按下，不会顺带拖窗口。

use aa_theme_iced::Theme as AppTheme;
use aa_ui_iced::{WindowButtonLayout, WindowControl, controls_group_with_padding};
use iced::widget::{Space, Widget, row};
use iced::{Alignment, Element, Length, Padding};

const CONTROL_INNER_PADDING: f32 = 8.0;

#[allow(clippy::too_many_arguments)]
pub fn view<'a, Message: Clone + 'a>(
    theme: &'a AppTheme,
    button_layout: &WindowButtonLayout,
    map_window_control: Option<&'a dyn Fn(WindowControl) -> Message>,
    leading: Vec<Element<'a, Message>>,
    trailing: Vec<Element<'a, Message>>,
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

    iced::widget::mouse_area(header)
        .on_press(on_drag)
        .on_double_click(on_double_click)
        .boxed()
}
