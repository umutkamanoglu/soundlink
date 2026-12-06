use crate::config::{SoundItem, SoundSource};
use crate::ui::{CategoryFilter, HotkeyTarget, SoundLinkApp};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::gpui::*;
use gpui_kit::prelude::FluentBuilder;

pub fn render_soundboard(
    app: &mut SoundLinkApp,
    _window: &mut Window,
    cx: &mut Context<SoundLinkApp>,
) -> impl IntoElement {
    let border = cx.theme().border;
    let card_bg = cx.theme().secondary;
    let muted_fg = cx.theme().muted_foreground;
    let accent = cx.theme().primary;

    let query = app.search_input.read(cx).value().to_lowercase();
    let filtered: Vec<(usize, SoundItem)> = app
        .config
        .sounds
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            let cat_ok = match app.category_filter {
                CategoryFilter::All => true,
                CategoryFilter::Local => matches!(item.source, SoundSource::Local { .. }) || item.is_downloaded(),
                CategoryFilter::Streams => matches!(item.source, SoundSource::Stream { .. }),
                CategoryFilter::Favorites => item.favorite,
            };
            let search_ok = query.is_empty() || item.title.to_lowercase().contains(&query);
            cat_ok && search_ok
        })
        .map(|(i, s)| (i, s.clone()))
        .collect();

    div()
        .v_flex()
        .flex_1()
        .h_full()
        .gap_4()
        .child(
            // Header & Quick URL Bar
            div()
                .v_flex()
                .gap_3()
                .p_4()
                .rounded_lg()
                .bg(card_bg)
                .border_1()
                .border_color(border)
                .child(
                    div()
                        .h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_lg()
                                .font_semibold()
                                .child("Ses Tahtası & Canlı Akış"),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .child(
                                    Button::new("add-local-btn")
                                        .label("+ Yerel Dosya Ekle")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.pick_and_add_local_files(cx);
                                        })),
                                )
                                .child(
                                    Button::new("stop-all-top-btn")
                                        .danger()
                                        .label("Tümünü Durdur")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.stop_all_sounds(cx);
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().flex_1().child(Input::new(&app.url_input)))
                        .child(
                            Button::new("stream-play-btn")
                                .primary()
                                .label("Linkten Çal (İndirmeden)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_and_play_url(false, window, cx);
                                })),
                        )
                        .child(
                            Button::new("stream-download-btn")
                                .label("Ekle & İndir")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_and_play_url(true, window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().w(px(300.)).child(Input::new(&app.search_input)))
                        .when_some(app.status_message.clone(), |el, msg| {
                            el.child(div().text_xs().text_color(muted_fg).child(msg))
                        }),
                ),
        )
        .child(
            // Sound List
            div()
                .v_flex()
                .flex_1()
                .gap_2()
                .overflow_hidden()
                .when(filtered.is_empty(), |el| {
                    el.child(
                        div()
                            .v_flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(border)
                            .p_8()
                            .child(
                                div()
                                    .text_base()
                                    .font_medium()
                                    .child("Henüz ses eklenmemiş"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted_fg)
                                    .child("Yukarıdan bir YouTube/SoundCloud linki yapıştırıp indirmeden çalabilir veya yerel ses dosyası ekleyebilirsiniz."),
                            ),
                    )
                })
                .children(filtered.into_iter().map(|(idx, item)| {
                    let id_str = item.id.clone();
                    let is_capturing = app.capturing_hotkey == Some(HotkeyTarget::Sound(id_str.clone()));
                    let has_hotkey = item.hotkey.is_some();
                    let hk_label = if is_capturing {
                        "Tuşa basın...".to_string()
                    } else if let Some(ref hk) = item.hotkey {
                        format!("⌨ {hk}")
                    } else {
                        "⌨ Kısayol Ata".to_string()
                    };
                    let is_stream_only =
                        matches!(item.source, SoundSource::Stream { .. }) && !item.is_downloaded();
                    let dl_progress = app.download_progress.get(&id_str).cloned();
                    let badge_text = if is_stream_only {
                        "Canlı Link"
                    } else if matches!(item.source, SoundSource::Stream { .. }) {
                        "İndirildi"
                    } else {
                        "Yerel"
                    };
                    let duration_text = item
                        .duration_secs
                        .map(format_duration)
                        .unwrap_or_else(|| "--:--".to_string());

                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .p_3()
                        .rounded_md()
                        .bg(card_bg)
                        .border_1()
                        .border_color(border)
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .flex_1()
                                .child(
                                    Button::new(SharedString::from(format!("play-{id_str}")))
                                        .primary()
                                        .label("Çal")
                                        .on_click(cx.listener({
                                            let id = id_str.clone();
                                            move |this, _, _, cx| {
                                                this.play_sound_by_id(&id, cx);
                                            }
                                        })),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_1()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_medium()
                                                .child(item.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .h_flex()
                                                .gap_2()
                                                .text_xs()
                                                .text_color(muted_fg)
                                                .child(
                                                    div()
                                                        .px_2()
                                                        .py(px(1.))
                                                        .rounded_sm()
                                                        .bg(accent.alpha(0.15))
                                                        .text_color(accent)
                                                        .child(badge_text),
                                                )
                                                .child(duration_text)
                                                .when_some(item.hotkey.clone(), |el, hk| {
                                                    el.child(format!("[{hk}]"))
                                                })
                                                .when_some(dl_progress, |el, (pct, msg)| {
                                                    el.child(format!("{msg} ({pct:.0}%)"))
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Button::new(SharedString::from(format!("hk-{id_str}")))
                                        .label(hk_label)
                                        .when(is_capturing, |b| b.primary())
                                        .on_click(cx.listener({
                                            let id = id_str.clone();
                                            move |this, _, _, cx| {
                                                this.start_hotkey_capture(
                                                    HotkeyTarget::Sound(id.clone()),
                                                    cx,
                                                );
                                            }
                                        })),
                                )
                                .when(has_hotkey, |el| {
                                    el.child(
                                        Button::new(SharedString::from(format!("hk-clr-{id_str}")))
                                            .label("×")
                                            .on_click(cx.listener({
                                                let id = id_str.clone();
                                                move |this, _, _, cx| {
                                                    this.clear_hotkey(
                                                        HotkeyTarget::Sound(id.clone()),
                                                        cx,
                                                    );
                                                }
                                            })),
                                    )
                                })
                                .when(is_stream_only, |el| {
                                    el.child(
                                        Button::new(SharedString::from(format!("dl-{id_str}")))
                                            .label("İndir")
                                            .on_click(cx.listener({
                                                let id = id_str.clone();
                                                move |this, _, _, cx| {
                                                    this.download_sound_by_id(&id, cx);
                                                }
                                            })),
                                    )
                                })
                                .child(
                                    Button::new(SharedString::from(format!("fav-{id_str}")))
                                        .label(if item.favorite { "★" } else { "☆" })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if let Some(s) = this.config.sounds.get_mut(idx) {
                                                s.favorite = !s.favorite;
                                                let _ = this.config.save();
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
                                    Button::new(SharedString::from(format!("del-{id_str}")))
                                        .label("Sil")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if idx < this.config.sounds.len() {
                                                this.config.sounds.remove(idx);
                                                let _ = this.config.save();
                                                cx.notify();
                                            }
                                        })),
                                ),
                        )
                })),
        )
}

fn format_duration(secs: f64) -> String {
    let total = secs.round() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins:02}:{rem:02}")
}
