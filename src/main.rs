mod audio;
mod config;
mod diagnostics;
mod hotkeys;
mod ui;
mod ytdlp;

use config::AppConfig;
use gpui_kit::component::{Root, Theme, ThemeMode};
use gpui_kit::gpui::*;
use ui::SoundLinkApp;

fn main() {
    tracing_subscriber::fmt::init();
    let config = AppConfig::load();
    let initial_dark = config.ui.dark_mode;

    let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
    app.run(move |cx| {
        gpui_kit::init(cx);
        let mode = if initial_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, None, cx);

        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);

        cx.spawn(async move |cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("SoundLink".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            cx.open_window(options, |window, cx| {
                let view = cx.new(|cx| SoundLinkApp::new(config, window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("Pencere açılamadı");
        })
        .detach();
    });
}
