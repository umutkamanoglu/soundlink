use crate::diagnostics::checker::{DiagnosticFixAction, DiagnosticStatus};
use crate::ui::SoundLinkApp;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::gpui::*;
use gpui_kit::prelude::FluentBuilder;

pub fn render_diagnostics(
    app: &mut SoundLinkApp,
    _window: &mut Window,
    cx: &mut Context<SoundLinkApp>,
) -> impl IntoElement {
    let border = cx.theme().border;
    let card_bg = cx.theme().secondary;
    let muted_fg = cx.theme().muted_foreground;
    let ok_color = rgb(0x22c55e);
    let warn_color = rgb(0xf59e0b);
    let crit_color = rgb(0xef4444);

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
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xl()
                                .font_semibold()
                                .child("Sorun Tespit ve Otomatik Düzeltme"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_fg)
                                .child("yt-dlp, FFmpeg, Sanal Mikrofon (VB-CABLE) ve ses akışı sağlığını denetler."),
                        ),
                )
                .child(
                    Button::new("rescan-diag-btn")
                        .primary()
                        .label("Sistemi Yeniden Tara")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_diagnostics(cx);
                        })),
                ),
        )
        .when_some(app.status_message.clone(), |el, msg| {
            el.child(
                div()
                    .p_3()
                    .rounded_md()
                    .bg(card_bg)
                    .border_1()
                    .border_color(border)
                    .text_sm()
                    .child(msg),
            )
        })
        .child(
            div()
                .v_flex()
                .gap_3()
                .children(app.diagnostics.iter().cloned().map(|item| {
                    let (badge_label, badge_color) = match item.status {
                        DiagnosticStatus::Ok => ("Sorunsuz", ok_color),
                        DiagnosticStatus::Warning => ("Uyarı", warn_color),
                        DiagnosticStatus::Critical => ("Kritik", crit_color),
                    };
                    let fix_action = item.fix_action.clone();
                    let fix_label = item.fix_label.unwrap_or("Otomatik Düzelt");

                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .p_4()
                        .rounded_lg()
                        .bg(card_bg)
                        .border_1()
                        .border_color(border)
                        .gap_4()
                        .child(
                            div()
                                .v_flex()
                                .gap_1()
                                .flex_1()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .px_2()
                                                .py(px(2.))
                                                .rounded_sm()
                                                .bg(Hsla::from(badge_color).alpha(0.18))
                                                .text_color(badge_color)
                                                .text_xs()
                                                .font_semibold()
                                                .child(badge_label),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_semibold()
                                                .child(item.title),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(muted_fg)
                                        .child(item.summary),
                                ),
                        )
                        .when_some(fix_action, |el, action| {
                            el.child(
                                Button::new(SharedString::from(format!("fix-{}", item.id)))
                                    .primary()
                                    .label(fix_label)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.run_diagnostic_fix(action.clone(), cx);
                                    })),
                            )
                        })
                })),
        )
        .child(
            div()
                .v_flex()
                .p_4()
                .rounded_lg()
                .bg(card_bg)
                .border_1()
                .border_color(border)
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .child("Discord / Oyunlara Nasıl Bağlanır? (3 Adım)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child("1. Yukarıdan VB-CABLE sürücüsünü tek tıkla kurup 'Sistemi Yeniden Tara'ya basın."),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child("2. Discord / Oyun ses ayarlarından Giriş Cihazı (Mikrofon) olarak 'CABLE Output (VB-Audio Virtual Cable)' seçin."),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_fg)
                        .child("3. Gerçek mikrofonunuzu kaybetmezsiniz: SoundLink, Mikrofon Passthrough ile kendi sesinizi ve ses tahtasını birleştirip karşı tarafa iletir."),
                ),
        )
}

#[allow(dead_code)]
fn _keep_enum_used(_: DiagnosticFixAction) {}
