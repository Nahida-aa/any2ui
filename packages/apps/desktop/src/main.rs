mod add_dialog;
mod app;
mod chrome;
mod sidebar;
mod sidebar_header;

fn main() -> iced::Result {
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title("any2ui")
        .theme(|_: &app::App| iced::Theme::CatppuccinMacchiato)
        .subscription(app::App::subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(1100.0, 760.0),
            // 自绘标题栏（aa_ui_iced::TitleBar）需要 CSD。
            decorations: false,
            ..Default::default()
        })
        .run()
}
