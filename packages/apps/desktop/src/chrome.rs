//! 窗口壳事件（对齐 aacode）：侧边栏 resize 靠全局指针事件驱动，
//! 透明手柄叠在 Stack 上，不占布局空间。

use aa_ui_iced::{SIDEBAR_RESIZE_HANDLE_SIZE, SidebarSide};
use iced::widget::{Space, Widget, column, container, mouse_area, row, stack};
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
    /// 自绘窗口边/角热区：按下时交给 winit 的 drag_resize_window。
    DragResize(window::Id, window::Direction),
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

/// 自绘窗口（`decorations: false`）四边/四角缩放热区。
///
/// 关掉系统装饰后 WM 不再提供可抓的边框，必须自己画透明热区并在 on_press
/// 里调 `window::drag_resize`（Wayland 走 xdg_toplevel.resize）。热区是透明的，
/// 只捕获鼠标，不遮挡下层；四角最后叠，命中面积比边条更大。
pub fn view_resize_handles<'a, M: Clone + 'a>(
    window_id: window::Id,
    on_resize: impl Fn(window::Id, window::Direction) -> M + Clone + 'a,
) -> Element<'a, M> {
    use iced::window::Direction;

    const EDGE: f32 = 5.0;
    const CORNER: f32 = 10.0;

    let area = |width: Length, height: Length, direction: Direction| {
        let interaction = match direction {
            Direction::North | Direction::South => iced::mouse::Interaction::ResizingVertically,
            Direction::East | Direction::West => iced::mouse::Interaction::ResizingHorizontally,
            // iced 斜向光标命名与直觉相反（同 aacode chrome.rs）。
            Direction::NorthWest | Direction::SouthEast => {
                iced::mouse::Interaction::ResizingDiagonallyDown
            }
            Direction::NorthEast | Direction::SouthWest => {
                iced::mouse::Interaction::ResizingDiagonallyUp
            }
        };
        container(
            mouse_area(Space::new().width(width).height(height))
                .on_press(on_resize(window_id, direction))
                .interaction(interaction),
        )
        .width(width)
        .height(height)
        .boxed()
    };

    // 上下边：整宽 5px。
    let vertical = column![
        area(Length::Fill, Length::Fixed(EDGE), Direction::North),
        Space::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        area(Length::Fill, Length::Fixed(EDGE), Direction::South),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    // 左右边：整高 5px。
    let horizontal = row![
        area(Length::Fixed(EDGE), Length::Fill, Direction::West),
        Space::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        area(Length::Fixed(EDGE), Length::Fill, Direction::East),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    // 四角：10x10，最后叠，盖住边条。
    let corners = column![
        row![
            area(
                Length::Fixed(CORNER),
                Length::Fixed(CORNER),
                Direction::NorthWest
            ),
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(CORNER))
                .boxed(),
            area(
                Length::Fixed(CORNER),
                Length::Fixed(CORNER),
                Direction::NorthEast
            ),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(CORNER))
        .boxed(),
        Space::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed(),
        row![
            area(
                Length::Fixed(CORNER),
                Length::Fixed(CORNER),
                Direction::SouthWest
            ),
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(CORNER))
                .boxed(),
            area(
                Length::Fixed(CORNER),
                Length::Fixed(CORNER),
                Direction::SouthEast
            ),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(CORNER))
        .boxed(),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    stack(vec![vertical.boxed(), horizontal.boxed(), corners.boxed()])
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}
