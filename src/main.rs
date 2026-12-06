mod audio;
mod config;
mod ytdlp;

use config::AppConfig;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Root, StyledExt as _, Theme, ThemeMode};
use gpui_kit::gpui::*;
use gpui_kit::prelude::FluentBuilder;

pub struct SoundLinkApp {
    config: AppConfig,
    active_tab: NavTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Soundboard,
    Settings,
    Diagnostics,
}

impl SoundLinkApp {
    fn new(config: AppConfig) -> Self {
        Self {
            config,
            active_tab: NavTab::Soundboard,
        }
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next_mode = if cx.theme().mode.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(next_mode, Some(window), cx);
        self.config.ui.dark_mode = next_mode.is_dark();
        let _ = self.config.save();
        cx.notify();
    }
}

impl Render for SoundLinkApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_dark = cx.theme().mode.is_dark();
        let bg = cx.theme().background;
        let sidebar_bg = cx.theme().secondary;
        let border = cx.theme().border;
        let fg = cx.theme().foreground;
        let muted_fg = cx.theme().muted_foreground;

        div()
            .h_flex()
            .size_full()
            .bg(bg)
            .text_color(fg)
            .child(
                // Sidebar
                div()
                    .v_flex()
                    .w(px(230.))
                    .h_full()
                    .bg(sidebar_bg)
                    .border_r_1()
                    .border_color(border)
                    .p_4()
                    .justify_between()
                    .child(
                        div()
                            .v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_semibold()
                                    .mb_4()
                                    .child("SoundLink"),
                            )
                            .child(
                                Button::new("nav-soundboard")
                                    .label("Ses Tahtası")
                                    .when(self.active_tab == NavTab::Soundboard, |b| b.primary())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_tab = NavTab::Soundboard;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("nav-settings")
                                    .label("Ayarlar")
                                    .when(self.active_tab == NavTab::Settings, |b| b.primary())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_tab = NavTab::Settings;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("nav-diagnostics")
                                    .label("Sorun Giderici")
                                    .when(self.active_tab == NavTab::Diagnostics, |b| b.primary())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_tab = NavTab::Diagnostics;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        Button::new("theme-toggle")
                            .label(if is_dark {
                                "Aydınlık Tema"
                            } else {
                                "Karanlık Tema"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_theme(window, cx);
                            })),
                    ),
            )
            .child(
                // Main Content
                div()
                    .v_flex()
                    .flex_1()
                    .h_full()
                    .p_6()
                    .gap_4()
                    .child(
                        div()
                            .text_xl()
                            .font_semibold()
                            .child(match self.active_tab {
                                NavTab::Soundboard => "Ses Tahtası",
                                NavTab::Settings => "Kapsamlı Ses & Sistem Ayarları",
                                NavTab::Diagnostics => "Sorun Tespit ve Otomatik Düzeltme",
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted_fg)
                            .child("SoundLink çekirdek iskeleti hazır. Ses motoru ve yt-dlp entegrasyonu yükleniyor..."),
                    ),
            )
    }
}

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

        let bounds = Bounds::centered(None, size(px(1160.), px(760.)), cx);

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
                let view = cx.new(|_| SoundLinkApp::new(config));
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("Pencere açılamadı");
        })
        .detach();
    });
}
