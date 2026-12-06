use crate::config::AudioFormat;
use crate::ui::{SettingsTab, SoundLinkApp};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::gpui::*;
use gpui_kit::prelude::FluentBuilder;

pub fn render_settings(
    app: &mut SoundLinkApp,
    _window: &mut Window,
    cx: &mut Context<SoundLinkApp>,
) -> impl IntoElement {
    let border = cx.theme().border;
    let card_bg = cx.theme().secondary;
    let muted_fg = cx.theme().muted_foreground;

    div()
        .v_flex()
        .flex_1()
        .h_full()
        .gap_4()
        .child(
            div()
                .h_flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_xl()
                        .font_semibold()
                        .child("Kapsamlı Ses & Sistem Ayarları"),
                )
                .child(
                    Button::new("refresh-devices-btn")
                        .label("Cihazları Yenile")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_devices(cx);
                        })),
                ),
        )
        .child(
            // Sub-tab bar
            div()
                .h_flex()
                .gap_2()
                .child(
                    Button::new("stab-audio")
                        .label("Ses & Mikrofon")
                        .when_else(
                            app.settings_tab == SettingsTab::AudioMic,
                            |b| b.primary(),
                            |b| b,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_tab = SettingsTab::AudioMic;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("stab-playback")
                        .label("Oynatma")
                        .when_else(
                            app.settings_tab == SettingsTab::Playback,
                            |b| b.primary(),
                            |b| b,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_tab = SettingsTab::Playback;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("stab-hotkeys")
                        .label("Kısayollar")
                        .when_else(
                            app.settings_tab == SettingsTab::Hotkeys,
                            |b| b.primary(),
                            |b| b,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_tab = SettingsTab::Hotkeys;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("stab-ytdlp")
                        .label("yt-dlp & İndirme")
                        .when_else(
                            app.settings_tab == SettingsTab::YtDlp,
                            |b| b.primary(),
                            |b| b,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings_tab = SettingsTab::YtDlp;
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .v_flex()
                .flex_1()
                .p_5()
                .rounded_lg()
                .bg(card_bg)
                .border_1()
                .border_color(border)
                .gap_4()
                .child(match app.settings_tab {
                    SettingsTab::AudioMic => {
                        let mon_name = app
                            .config
                            .audio
                            .monitor_device
                            .clone()
                            .unwrap_or_else(|| "Varsayılan Sistem Çıkışı".to_string());
                        let vmic_name = app
                            .config
                            .audio
                            .virtual_mic_device
                            .clone()
                            .unwrap_or_else(|| "Seçili Değil (VB-CABLE Önerilir)".to_string());
                        let mic_name = app
                            .config
                            .audio
                            .real_mic_device
                            .clone()
                            .unwrap_or_else(|| "Varsayılan Mikrofon".to_string());

                        div()
                            .v_flex()
                            .gap_4()
                            .child(setting_row(
                                "Hoparlör / Kulaklık (Monitor)",
                                &mon_name,
                                Button::new("cycle-mon-dev")
                                    .label("Değiştir")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cycle_monitor_device(cx);
                                    })),
                                muted_fg,
                            ))
                            .child(setting_row(
                                "Sanal Mikrofon Çıkışı (VB-CABLE)",
                                &vmic_name,
                                Button::new("cycle-vmic-dev")
                                    .label("Değiştir")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cycle_virtual_mic_device(cx);
                                    })),
                                muted_fg,
                            ))
                            .child(setting_row(
                                "Gerçek Mikrofon Girişi",
                                &mic_name,
                                Button::new("cycle-mic-dev")
                                    .label("Değiştir")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.cycle_real_mic_device(cx);
                                    })),
                                muted_fg,
                            ))
                            .child(setting_row(
                                "Örneklem Hızı (Sample Rate)",
                                &format!("{} Hz", app.config.audio.sample_rate),
                                Button::new("toggle-sr-btn")
                                    .label("44.1 / 48 kHz")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.config.audio.sample_rate =
                                            if this.config.audio.sample_rate == 48_000 {
                                                44_100
                                            } else {
                                                48_000
                                            };
                                        this.apply_audio_settings(cx);
                                    })),
                                muted_fg,
                            ))
                            .child(
                                Switch::new("sw-mic-pass")
                                    .checked(app.config.audio.mic_passthrough)
                                    .label("Mikrofon Passthrough (Sesinizi ses tahtasıyla birleştir)")
                                    .on_click(cx.listener(|this, checked, _, cx| {
                                        this.config.audio.mic_passthrough = *checked;
                                        this.apply_audio_settings(cx);
                                    })),
                            )
                            .child(
                                Switch::new("sw-noise-gate")
                                    .checked(app.config.audio.noise_gate_enabled)
                                    .label("Gürültü Kapısı (Noise Gate)")
                                    .on_click(cx.listener(|this, checked, _, cx| {
                                        this.config.audio.noise_gate_enabled = *checked;
                                        this.apply_audio_settings(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div().text_sm().child(format!(
                                            "Mikrofon Kazancı (Gain): {:.0}%",
                                            app.config.audio.mic_gain * 100.0
                                        )),
                                    )
                                    .child(Slider::new(&app.mic_gain_slider)),
                            )
                            .child(
                                div()
                                    .v_flex()
                                    .gap_1()
                                    .child(
                                        div().text_sm().child(format!(
                                            "Noise Gate Eşiği: {:.0} dB",
                                            app.config.audio.noise_gate_db
                                        )),
                                    )
                                    .child(Slider::new(&app.noise_gate_slider)),
                            )
                            .into_any_element()
                    }
                    SettingsTab::Playback => div()
                        .v_flex()
                        .gap_4()
                        .child(
                            Switch::new("sw-overlap")
                                .checked(app.config.playback.overlap_sounds)
                                .label("Çoklu Ses Çalma (Overlap — önceki sesi kesmeden üstüne çal)")
                                .on_click(cx.listener(|this, checked, _, cx| {
                                    this.config.playback.overlap_sounds = *checked;
                                    this.apply_playback_settings(cx);
                                })),
                        )
                        .child(
                            Switch::new("sw-norm")
                                .checked(app.config.playback.normalize_enabled)
                                .label("Otomatik Ses Normalizasyonu")
                                .on_click(cx.listener(|this, checked, _, cx| {
                                    this.config.playback.normalize_enabled = *checked;
                                    this.apply_playback_settings(cx);
                                })),
                        )
                        .child(
                            Switch::new("sw-ducking")
                                .checked(app.config.playback.auto_ducking)
                                .label("Auto-Ducking (Konuşurken ses tahtasını otomatik kıs)")
                                .on_click(cx.listener(|this, checked, _, cx| {
                                    this.config.playback.auto_ducking = *checked;
                                    this.apply_playback_settings(cx);
                                })),
                        )
                        .into_any_element(),
                    SettingsTab::Hotkeys => div()
                        .v_flex()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .child(format!(
                                    "Tümünü Durdur: {}",
                                    app.config
                                        .hotkeys
                                        .stop_all
                                        .as_deref()
                                        .unwrap_or("Atanmadı")
                                )),
                        )
                        .child(
                            div()
                                .text_sm()
                                .child(format!(
                                    "Duraklat / Devam Et: {}",
                                    app.config
                                        .hotkeys
                                        .pause_resume
                                        .as_deref()
                                        .unwrap_or("Atanmadı")
                                )),
                        )
                        .child(
                            div()
                                .text_sm()
                                .child(format!(
                                    "Mikrofon Sustur: {}",
                                    app.config
                                        .hotkeys
                                        .toggle_mic_mute
                                        .as_deref()
                                        .unwrap_or("Atanmadı")
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .child("Global kısayollar oyun ve diğer uygulamaların içindeyken de aktif çalışır."),
                        )
                        .into_any_element(),
                    SettingsTab::YtDlp => div()
                        .v_flex()
                        .gap_4()
                        .child(setting_row(
                            "Tercih Edilen İndirme Formatı",
                            app.config.ytdlp.preferred_format.as_str().to_uppercase().as_str(),
                            Button::new("cycle-fmt-btn")
                                .label("Format Değiştir")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.config.ytdlp.preferred_format =
                                        match this.config.ytdlp.preferred_format {
                                            AudioFormat::Opus => AudioFormat::Mp3,
                                            AudioFormat::Mp3 => AudioFormat::Wav,
                                            AudioFormat::Wav => AudioFormat::Flac,
                                            AudioFormat::Flac => AudioFormat::Opus,
                                        };
                                    let _ = this.config.save();
                                    cx.notify();
                                })),
                            muted_fg,
                        ))
                        .child(setting_row(
                            "İndirme Klasörü",
                            &app.config.ytdlp.download_dir.to_string_lossy(),
                            Button::new("open-dl-dir")
                                .label("Klasörü Aç")
                                .on_click(cx.listener(|this, _, _, _| {
                                    let _ = std::fs::create_dir_all(&this.config.ytdlp.download_dir);
                                    let _ = open::that(&this.config.ytdlp.download_dir);
                                })),
                            muted_fg,
                        ))
                        .into_any_element(),
                }),
        )
}

fn setting_row(
    title: &str,
    value: &str,
    action: impl IntoElement,
    muted_fg: Hsla,
) -> impl IntoElement {
    div()
        .h_flex()
        .justify_between()
        .items_center()
        .gap_4()
        .child(
            div()
                .v_flex()
                .gap_1()
                .child(div().text_sm().font_medium().child(title.to_string()))
                .child(div().text_xs().text_color(muted_fg).child(value.to_string())),
        )
        .child(action)
}
