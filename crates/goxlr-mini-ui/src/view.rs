//! Wayland-native GPUI view for controlling the GoXLR Mini daemon.

use goxlr_mini_proto::{InputDevice, IpcRequest, MicEqBand, OutputDevice, Submix};
use gpui::{App, Context, Div, SharedString, Stateful, Window, div, prelude::*, px, rgb};

use crate::model::{
    ConnectionBadgeTone, UiState, available_presets, build_eq_step_request,
    build_mix_select_request, build_mute_toggle_request, build_preset_apply_request,
    build_reload_soft_pickup_request, build_route_toggle_request, build_volume_step_request,
    pickup_badge,
};

pub struct GoXlrMiniView {
    pub state: UiState,
    presets: Vec<String>,
}

impl GoXlrMiniView {
    #[must_use]
    pub fn new(mut state: UiState, cx: &mut Context<Self>) -> Self {
        let _ = state.refresh_from_daemon();
        let presets = available_presets();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(150))
                    .await;
                let res = this.update(cx, |view, cx| {
                    if view.state.refresh_from_daemon() {
                        cx.notify();
                    }
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self { state, presets }
    }

    fn send_action(&mut self, req: IpcRequest, cx: &mut Context<Self>) {
        self.state.dispatch_request(&req);
        cx.notify();
    }
}

impl Render for GoXlrMiniView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let profile = self.state.active_profile();
        let fw = self.state.firmware_version();
        let faders = self.state.faders();
        let (badge_text, badge_tone) = self.state.connection_badge();
        let badge_bg = match badge_tone {
            ConnectionBadgeTone::Connected => rgb(0x14532d),
            ConnectionBadgeTone::Mock => rgb(0x164e63),
            ConnectionBadgeTone::Unplugged => rgb(0x78350f),
            ConnectionBadgeTone::Offline => rgb(0x7f1d1d),
        };

        let mix_a_active = profile.monitored_mix == Submix::MixA;
        let show_mix2 = fw.supports_mix2_routing();

        div()
            .flex()
            .flex_col()
            .size_full()
            .p_4()
            .gap_3()
            .bg(rgb(0x11141a))
            .text_color(rgb(0xe5e7eb))
            .text_sm()
            .child(self.render_header(&badge_text, badge_bg, mix_a_active, cx))
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(0x181d26))
                    .border_1()
                    .border_color(rgb(0x27303f))
                    .text_xs()
                    .text_color(rgb(0x9ca3af))
                    .child(self.state.banner.clone()),
            )
            .when(!self.presets.is_empty(), |root| {
                root.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(rgb(0x9ca3af))
                                .child("Presets:"),
                        )
                        .children(self.presets.iter().enumerate().map(|(i, name)| {
                            let target_name = name.clone();
                            action_btn(("preset-pill", i), target_name.clone(), rgb(0x1f2937))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.send_action(build_preset_apply_request(&target_name), cx);
                                }))
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .flex_1()
                    .child(self.render_faders_column(&faders, cx))
                    .child(self.render_right_column(&profile, show_mix2, cx)),
            )
    }
}

impl GoXlrMiniView {
    fn render_header(
        &self,
        badge_text: &str,
        badge_bg: gpui::Rgba,
        mix_a_active: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(0x38bdf8))
                            .child("GoXLR Mini (1220:8fe4)"),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(badge_bg)
                            .text_xs()
                            .text_color(rgb(0xffffff))
                            .child(badge_text.to_owned()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        action_btn(
                            "mix-a",
                            "Mix A",
                            if mix_a_active {
                                rgb(0x0ea5e9)
                            } else {
                                rgb(0x1f2937)
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send_action(build_mix_select_request(Submix::MixA), cx);
                        })),
                    )
                    .child(
                        action_btn(
                            "mix-b",
                            "Mix B",
                            if !mix_a_active {
                                rgb(0x0ea5e9)
                            } else {
                                rgb(0x1f2937)
                            },
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.send_action(build_mix_select_request(Submix::MixB), cx);
                        })),
                    )
                    .child(
                        action_btn("refresh", "Refresh", rgb(0x1f2937)).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.state.refresh_from_daemon();
                                this.presets = available_presets();
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        action_btn("reload-sp", "Reload", rgb(0x1f2937)).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.send_action(build_reload_soft_pickup_request(), cx);
                            },
                        )),
                    )
                    .child(
                        action_btn("save-prof", "Save", rgb(0x14532d)).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.send_action(IpcRequest::SaveProfile { path: None }, cx);
                            },
                        )),
                    ),
            )
    }

    fn render_faders_column(
        &self,
        faders: &[goxlr_mini_proto::FaderStatusSnapshot; 4],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w(px(370.0))
            .p_3()
            .rounded_lg()
            .bg(rgb(0x161b23))
            .border_1()
            .border_color(rgb(0x27303f))
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xd1d5db))
                    .child("Physical Faders (Soft-Pickup Enabled)"),
            )
            .children(faders.iter().enumerate().map(|(idx, f)| {
                let ch = f.channel;
                let vol = f.target_volume;
                let muted = f.muted;
                let (pickup_text, latched) = pickup_badge(f.pickup);
                let fill_w = px(f32::from(vol) * 0.72);

                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(0x1e2430))
                    .border_1()
                    .border_color(rgb(0x2d3748))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(format!(
                                "{}: {:?}",
                                f.fader.label(),
                                ch
                            )))
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(if latched {
                                        rgb(0x14532d)
                                    } else {
                                        rgb(0x78350f)
                                    })
                                    .text_xs()
                                    .text_color(rgb(0xffffff))
                                    .child(pickup_text),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(action_btn(("vol-dn", idx), "-", rgb(0x374151)).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.send_action(build_volume_step_request(ch, vol, -12), cx);
                                }),
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(14.0))
                                    .rounded_sm()
                                    .bg(rgb(0x0f172a))
                                    .overflow_hidden()
                                    .child(div().h_full().w(fill_w).bg(rgb(0x22d3ee))),
                            )
                            .child(action_btn(("vol-up", idx), "+", rgb(0x374151)).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.send_action(build_volume_step_request(ch, vol, 12), cx);
                                }),
                            ))
                            .child(div().w(px(36.0)).text_xs().child(format!("{:>3}", vol)))
                            .child(
                                action_btn(
                                    ("mute", idx),
                                    if muted { "MUTED" } else { "LIVE" },
                                    if muted { rgb(0x991b1b) } else { rgb(0x0f766e) },
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.send_action(build_mute_toggle_request(ch, muted), cx);
                                    },
                                )),
                            ),
                    )
            }))
    }

    fn render_right_column(
        &self,
        profile: &goxlr_mini_proto::MiniProfile,
        show_mix2: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let inputs = [
            ("Mic", InputDevice::Microphone),
            ("Sys", InputDevice::System),
            ("Game", InputDevice::Game),
            ("Chat", InputDevice::Chat),
            ("Music", InputDevice::Music),
            ("Smpl", InputDevice::Samples),
        ];
        let mut outputs: Vec<(&'static str, OutputDevice)> = vec![
            ("HP", OutputDevice::Headphones),
            ("Bcast", OutputDevice::BroadcastMix),
            ("Line", OutputDevice::LineOut),
            ("ChatMic", OutputDevice::ChatMic),
        ];
        if show_mix2 {
            outputs.push(("Mix2", OutputDevice::Mix2));
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_lg()
                    .bg(rgb(0x161b23))
                    .border_1()
                    .border_color(rgb(0x27303f))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(0xd1d5db))
                            .child("Routing Matrix (Click to Toggle)"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_1()
                            .child(div().w(px(54.0)).text_xs().child("In \\ Out"))
                            .children(outputs.iter().map(|(label, _)| {
                                div()
                                    .w(px(64.0))
                                    .text_xs()
                                    .text_color(rgb(0x9ca3af))
                                    .child(*label)
                            })),
                    )
                    .children(inputs.iter().enumerate().map(|(row_i, &(in_lbl, input))| {
                        let row = *profile.routing.row(input);
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(div().w(px(54.0)).text_xs().child(in_lbl))
                            .children(outputs.iter().enumerate().map(|(col_i, &(_, output))| {
                                let enabled = row.get(output);
                                let id_key = row_i * 10 + col_i;
                                div()
                                    .id(("route-cell", id_key))
                                    .w(px(64.0))
                                    .h(px(22.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_sm()
                                    .cursor_pointer()
                                    .bg(if enabled {
                                        rgb(0x0284c7)
                                    } else {
                                        rgb(0x1f2937)
                                    })
                                    .text_xs()
                                    .text_color(rgb(0xffffff))
                                    .child(if enabled { "ON" } else { "-" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send_action(
                                            build_route_toggle_request(input, output, enabled),
                                            cx,
                                        );
                                    }))
                            }))
                    })),
            )
            .child(self.render_mic_card(profile, cx))
    }

    fn render_mic_card(
        &self,
        profile: &goxlr_mini_proto::MiniProfile,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(0x161b23))
            .border_1()
            .border_color(rgb(0x27303f))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(rgb(0xd1d5db))
                            .child("Mic 6-Band EQ & Dynamics (0x80b)"),
                    )
                    .child(div().text_xs().text_color(rgb(0x9ca3af)).child(format!(
                        "{:?} (+48V {}) {} dB | Gate {} dB | Comp {}:1 @ {} dB",
                        profile.mic.mic_type,
                        if profile.mic.mic_type.has_phantom_power() {
                            "ON"
                        } else {
                            "OFF"
                        },
                        profile.mic.gain_db,
                        profile.mic.gate.threshold_db,
                        profile.mic.comp.ratio,
                        profile.mic.comp.threshold_db
                    ))),
            )
            .child(div().flex().flex_row().flex_wrap().gap_2().children(
                MicEqBand::ALL.iter().enumerate().map(|(i, &band)| {
                    let gain = profile.mic.eq.gain_db(band);
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(0x1e2430))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(0x9ca3af))
                                .child(band.label()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(format!("{gain:+} dB")),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap_1()
                                .child(action_btn(("eq-dn", i), "-", rgb(0x374151)).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.send_action(build_eq_step_request(band, gain, -1), cx);
                                    }),
                                ))
                                .child(action_btn(("eq-up", i), "+", rgb(0x374151)).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        this.send_action(build_eq_step_request(band, gain, 1), cx);
                                    }),
                                )),
                        )
                }),
            ))
    }
}

fn action_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    bg: gpui::Rgba,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded_sm()
        .cursor_pointer()
        .bg(bg)
        .text_xs()
        .text_color(rgb(0xffffff))
        .hover(|s| s.opacity(0.85))
        .child(label.into())
}

pub fn launch_app(state: UiState) {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = gpui::Bounds::centered(None, gpui::size(px(940.0), px(620.0)), cx);
        let opening = cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("GoXLR Mini".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| GoXlrMiniView::new(state, cx)),
        );
        cx.spawn(async move |cx| {
            if let Err(err) = opening.await {
                eprintln!("failed to open GoXLR Mini GPUI window: {err}");
                cx.update(|cx| cx.quit());
            } else {
                cx.update(|cx| cx.activate(true));
            }
        })
        .detach();
    });
}
