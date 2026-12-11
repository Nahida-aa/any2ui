mod add_dialog;
mod app;
mod chrome;
mod sidebar;
mod sidebar_header;

fn main() -> iced::Result {
    // daemon 支持多窗口（开发者工具是独立窗口）；application 只能单窗口。
    iced::daemon(app::App::boot, app::App::update, app::App::view)
        .title(app::App::title)
        .theme(theme)
        .subscription(app::App::subscription)
        .run()
}

fn theme(_: &app::App, _: iced::window::Id) -> iced::Theme {
    iced::Theme::CatppuccinMacchiato
}
