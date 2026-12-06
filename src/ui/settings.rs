use crate::ui::{HotkeyTarget, SettingsTab, SoundLinkApp};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::select::Select;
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
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.refresh_devices(window, cx);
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
                    SettingsTab::AudioMic => div()
                        .v_flex()
                        .gap_4()
                        .child(dropdown_row(
                            "Hoparlör / Kulaklık (Monitor)",
                            "Sesleri kendi kulaklığınızdan veya hoparlörünüzden duymak için çıkış seçin.",
                            Select::new(&app.monitor_select),
                            muted_fg,
                        ))
                        .child(dropdown_row(
                            "Sanal Mikrofon Çıkışı (VB-CABLE)",
                            "Discord / Oyun içi sohbete gönderilecek sanal ses kablosunu seçin.",
                            Select::new(&app.vmic_select),
                            muted_fg,
                        ))
                        .child(dropdown_row(
                            "Gerçek Mikrofon Girişi",
                            "Ses tahtasıyla birleştirilecek fiziksel mikrofonunuzu seçin.",
                            Select::new(&app.mic_select),
                            muted_fg,
                        ))
                        .child(dropdown_row(
                            "Örneklem Hızı (Sample Rate)",
                            "Windows ses cihazlarınızla eşleşen hızı seçin (önerilen: 48000 Hz).",
                            Select::new(&app.sample_rate_select),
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
                        .into_any_element(),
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
                    SettingsTab::Hotkeys => {
                        let global_rows = vec![
                            (
                                "stop-all",
                                "Tüm Sesleri Durdur",
                                "Çalan tüm sesleri ve canlı akışları anında keser.",
                                app.config.hotkeys.stop_all.clone(),
                                HotkeyTarget::StopAll,
                            ),
                            (
                                "pause-resume",
                                "Duraklat / Devam Et",
                                "Aktif sesleri duraklatır veya devam ettirir.",
                                app.config.hotkeys.pause_resume.clone(),
                                HotkeyTarget::TogglePause,
                            ),
                            (
                                "mic-mute",
                                "Mikrofonu Sustur / Aç",
                                "Gerçek mikrofon passthrough sesini açar veya kapatır.",
                                app.config.hotkeys.toggle_mic_mute.clone(),
                                HotkeyTarget::ToggleMicMute,
                            ),
                            (
                                "mic-pass",
                                "Mikrofon Passthrough Aç / Kapat",
                                "Mikrofon birleştirme özelliğini açar veya kapatır.",
                                app.config.hotkeys.toggle_passthrough.clone(),
                                HotkeyTarget::TogglePassthrough,
                            ),
                        ];

                        let mut global_elems = Vec::new();
                        for (key_id, title, desc, current, target) in global_rows {
                            let is_cap = app.capturing_hotkey == Some(target.clone());
                            global_elems.push(hotkey_row(
                                key_id,
                                title,
                                desc,
                                current,
                                is_cap,
                                target,
                                muted_fg,
                                cx,
                            ));
                        }

                        let mut sound_elems = Vec::new();
                        let sounds_snapshot = app.config.sounds.clone();
                        for s in sounds_snapshot {
                            let target = HotkeyTarget::Sound(s.id.clone());
                            let is_cap = app.capturing_hotkey == Some(target.clone());
                            sound_elems.push(hotkey_row(
                                &s.id,
                                &s.title,
                                "Bu sesi tek tuşla çalmak için kısayol atayın.",
                                s.hotkey,
                                is_cap,
                                target,
                                muted_fg,
                                cx,
                            ));
                        }

                        div()
                            .v_flex()
                            .gap_4()
                            .child(
                                div()
                                    .text_sm()
                                    .font_semibold()
                                    .child("Genel Uygulama Kısayolları"),
                            )
                            .children(global_elems)
                            .when(!sound_elems.is_empty(), |el| {
                                el.child(
                                    div()
                                        .pt_3()
                                        .border_t_1()
                                        .border_color(border)
                                        .text_sm()
                                        .font_semibold()
                                        .child("Kayıtlı Ses Kısayolları"),
                                )
                                .children(sound_elems)
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted_fg)
                                    .child("Not: Kısayollar oyun veya Discord içindeyken de global olarak çalışır. Atamak için 'Kısayol Ata'ya basıp istediğiniz tuşa basın."),
                            )
                            .into_any_element()
                    }
                    SettingsTab::YtDlp => div()
                        .v_flex()
                        .gap_4()
                        .child(dropdown_row(
                            "Tercih Edilen İndirme Formatı",
                            "Linklerden indirilecek ses dosyalarının formatını seçin.",
                            Select::new(&app.format_select),
                            muted_fg,
                        ))
                        .child(
                            div()
                                .h_flex()
                                .justify_between()
                                .items_center()
                                .gap_4()
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .child(div().text_sm().font_medium().child("İndirme Klasörü"))
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child(app.config.ytdlp.download_dir.to_string_lossy().to_string()),
                                        ),
                                )
                                .child(
                                    Button::new("open-dl-dir")
                                        .label("Klasörü Aç")
                                        .on_click(cx.listener(|this, _, _, _| {
                                            let _ = std::fs::create_dir_all(&this.config.ytdlp.download_dir);
                                            let _ = open::that(&this.config.ytdlp.download_dir);
                                        })),
                                ),
                        )
                        .into_any_element(),
                }),
        )
}

fn hotkey_row(
    id_suffix: &str,
    title: &str,
    description: &str,
    current: Option<String>,
    is_capturing: bool,
    target: HotkeyTarget,
    muted_fg: Hsla,
    cx: &mut Context<SoundLinkApp>,
) -> AnyElement {
    let has_value = current.is_some();
    let btn_label = if is_capturing {
        "Tuşa basın...".to_string()
    } else if let Some(ref hk) = current {
        format!("⌨ {hk}")
    } else {
        "⌨ Kısayol Ata".to_string()
    };

    let t_assign = target.clone();
    let t_clear = target;

    div()
        .h_flex()
        .justify_between()
        .items_center()
        .gap_4()
        .child(
            div()
                .v_flex()
                .gap_1()
                .flex_1()
                .child(div().text_sm().font_medium().child(title.to_string()))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child(description.to_string()),
                ),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(
                    Button::new(SharedString::from(format!("set-hk-{id_suffix}")))
                        .label(btn_label)
                        .when(is_capturing, |b| b.primary())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_hotkey_capture(t_assign.clone(), cx);
                        })),
                )
                .when(has_value, |el| {
                    el.child(
                        Button::new(SharedString::from(format!("clr-hk-{id_suffix}")))
                            .label("Temizle")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.clear_hotkey(t_clear.clone(), cx);
                            })),
                    )
                }),
        )
        .into_any_element()
}

fn dropdown_row(
    title: &str,
    description: &str,
    control: impl IntoElement,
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
                .flex_1()
                .child(div().text_sm().font_medium().child(title.to_string()))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child(description.to_string()),
                ),
        )
        .child(div().w(px(320.)).child(control))
}
