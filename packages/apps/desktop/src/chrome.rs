//! 窗口壳事件（对齐 aacode）：侧边栏 resize 靠全局指针事件驱动，
//! 透明手柄叠在 Stack 上，不占布局空间。

use aa_ui_iced::{SIDEBAR_RESIZE_HANDLE_SIZE, SidebarSide};
use iced::widget::{Space, Widget, container, mouse_area, row, stack};
use iced::{Element, Length, Point, Size, Task, window};

#[derive(Debug, Default)]
pub struct State {
    pub resizing_sidebar: Option<SidebarSide>,
    pub last_cursor: Option<Point>,
    pub viewport: Size,
    /// aacode 同款：按下只标记，第一次移动才真正 drag，避免和双击最大化冲突。
    pub pending_drag: Option<window::Id>,
}

#[derive(Clone, Debug)]
pub enum Message {
    ToggleSidebar(SidebarSide),
    SidebarResizeStart(SidebarSide),
    SidebarResetWidth(SidebarSide),
    CursorMoved(Point, window::Id),
    MouseUp,
    Resized(Size),
    /// F12：切换开发者工具面板（显式接入）。
    ToggleDevtools,
}

pub fn subscription() -> iced::Subscription<crate::app::Message> {
    iced::event::listen_with(on_event)
}

pub fn on_event(
    event: iced::Event,
    _status: iced::event::Status,
    window_id: window::Id,
) -> Option<crate::app::Message> {
    let message = match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Message::CursorMoved(position, window_id)
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => Message::MouseUp,
        iced::Event::Window(iced::window::Event::Resized(size)) => Message::Resized(size),
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::F12),
            ..
        }) => Message::ToggleDevtools,
        _ => return None,
    };
    Some(crate::app::Message::Chrome(message))
}

/// 左侧栏右边缘的透明 6px 手柄。只有打开时才叠上去。
pub fn view_handles<'a, M: Clone + 'a>(
    width: f32,
    open: bool,
    on_start: impl Fn(SidebarSide) -> M + 'a,
    on_reset: impl Fn(SidebarSide) -> M + 'a,
) -> Element<'a, M> {
    let mut layers = stack(Vec::<Element<'_, M>>::new())
        .width(Length::Fill)
        .height(Length::Fill);

    if open && width > SIDEBAR_RESIZE_HANDLE_SIZE {
        let handle = mouse_area(
            container(Space::new())
                .width(SIDEBAR_RESIZE_HANDLE_SIZE)
                .height(Length::Fill),
        )
        .interaction(iced::mouse::Interaction::ResizingHorizontally)
        .on_press(on_start(SidebarSide::Left))
        .on_double_click(on_reset(SidebarSide::Left));

        layers = layers.push(
            container(row![
                Space::new()
                    .width(width - SIDEBAR_RESIZE_HANDLE_SIZE)
                    .boxed(),
                handle.boxed(),
            ])
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        );
    }

    layers.boxed()
}

/// 窗口动作都要 id，异步问一次再串上（iced 没有主窗口常量）。
pub fn window_task<T: Send + 'static>(
    action: impl Fn(window::Id) -> Task<T> + Send + 'static,
) -> Task<T> {
    window::latest().then(move |id| match id {
        Some(id) => action(id),
        None => Task::none(),
    })
}

