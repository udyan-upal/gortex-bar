use crate::format;
use crate::gortex::actions::DaemonAction;
use crate::gortex::cli;
use crate::gortex::models::Snapshot;
use crate::ui::app_model::{AppModel, ToastMessage};
use crate::ui::assets::{
    ICON_EXTERNAL, ICON_GEAR, ICON_MARK, ICON_POWER, ICON_REFRESH, ICON_STOP, ICON_SYNC, ICON_WARN,
};
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, Entity, FontWeight, SharedString,
    Transformation, div, percentage, px, svg,
};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotKind {
    Ok,
    Warn,
    Off,
}

pub fn status_dot(kind: DotKind, size_px: f32, theme: &Theme) -> Div {
    let color = match kind {
        DotKind::Ok => theme.accent,
        DotKind::Warn => theme.warn,
        DotKind::Off => theme.text_3,
    };
    div()
        .w(px(size_px))
        .h(px(size_px))
        .rounded_full()
        .bg(color)
        .flex_none()
}

pub fn icon_button(
    id: impl Into<SharedString>,
    icon_path: &'static str,
    icon_size: f32,
    theme: &Theme,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let fill = theme.fill;
    let text_1 = theme.text_1;
    let text_2 = theme.text_2;
    div()
        .id(id.into())
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .text_color(text_2)
        .cursor_pointer()
        .flex_none()
        .hover(move |s| s.bg(fill).text_color(text_1))
        .on_click(move |_, _, cx| on_click(cx))
        .child(
            svg()
                .path(icon_path)
                .size(px(icon_size))
                .text_color(text_2),
        )
}

pub fn header_bar(left: AnyElement, right: Option<AnyElement>) -> Div {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .pt(px(12.0))
        .pr(px(10.0))
        .pb(px(7.5))
        .pl(px(14.0))
        .flex_none()
        .child(left);

    if let Some(right_el) = right {
        row = row.child(right_el);
    }

    row
}

pub fn brand_left(snapshot: Option<&Snapshot>, theme: &Theme) -> AnyElement {
    let version = snapshot
        .and_then(|s| s.daemon.as_ref())
        .map(|d| d.version.split('+').next().unwrap_or("").to_string())
        .unwrap_or_default();

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_1)
                .child(
                    svg()
                        .path(ICON_MARK)
                        .size(px(15.0))
                        .text_color(theme.text_1)
                        .opacity(0.85),
                )
                .child("gortex"),
        )
        .when(!version.is_empty(), |el| {
            el.child(div().text_size(px(10.5)).text_color(theme.text_3).child(version))
        })
        .into_any_element()
}

pub fn overview_header_actions(
    model_entity: Entity<AppModel>,
    opening_dashboard: bool,
    dashboard_running: bool,
    busy: bool,
    theme: &Theme,
) -> AnyElement {
    let label = if opening_dashboard {
        "Opening…"
    } else {
        "Dashboard"
    };

    let btn_bg = theme.btn_bg;
    let btn_hover = theme.btn_hover;
    let btn_border = theme.btn_border;
    let text_1 = theme.text_1;
    let text_2 = theme.text_2;
    let hair = theme.hair;
    let fill = theme.fill;
    let danger = theme.danger;
    let danger_bg = theme.danger_bg;

    let dash_control: AnyElement = if dashboard_running {
        let open_entity = model_entity.clone();
        let stop_entity = model_entity.clone();
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(22.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(btn_border)
            .bg(btn_bg)
            .overflow_hidden()
            .flex_none()
            .child(
                div()
                    .id("dash-open-live")
                    .h_full()
                    .px(px(7.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text_1)
                    .when(opening_dashboard, |s| s.opacity(0.55).cursor_default())
                    .when(!opening_dashboard, |s| {
                        s.cursor_pointer().hover(move |h| h.bg(fill))
                    })
                    .on_click(move |_, _, cx| {
                        open_entity.update(cx, |m, cx| m.open_dashboard(cx));
                    })
                    .child(status_dot(DotKind::Ok, 5.0, theme))
                    .child(label)
                    .child(
                        svg()
                            .path(ICON_EXTERNAL)
                            .size(px(11.0))
                            .text_color(text_2),
                    ),
            )
            .child(
                div()
                    .id("dash-stop-btn")
                    .w(px(22.0))
                    .h_full()
                    .border_l_1()
                    .border_color(hair)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(text_2)
                    .cursor_pointer()
                    .hover(move |h| h.bg(danger_bg).text_color(danger))
                    .on_click(move |_, _, cx| {
                        stop_entity.update(cx, |m, cx| m.stop_dashboard(cx));
                    })
                    .child(svg().path(ICON_STOP).size(px(10.0)).text_color(text_2)),
            )
            .into_any_element()
    } else {
        let open_entity = model_entity.clone();
        div()
            .id("dash-open-btn")
            .h(px(22.0))
            .px(px(8.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(btn_border)
            .bg(btn_bg)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .text_size(px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_1)
            .when(opening_dashboard, |s| s.opacity(0.55).cursor_default())
            .when(!opening_dashboard, |s| {
                s.cursor_pointer().hover(move |h| h.bg(btn_hover))
            })
            .on_click(move |_, _, cx| {
                open_entity.update(cx, |m, cx| m.open_dashboard(cx));
            })
            .child(label)
            .child(
                svg()
                    .path(ICON_EXTERNAL)
                    .size(px(11.0))
                    .text_color(text_2),
            )
            .into_any_element()
    };

    let refresh_entity = model_entity.clone();
    let refresh_btn = div()
        .id("hdr-refresh")
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |h| h.bg(fill))
        .on_click(move |_, _, cx| {
            refresh_entity.update(cx, |m, cx| m.refresh_now("manual", cx));
        })
        .child(
            svg()
                .path(ICON_REFRESH)
                .size(px(14.0))
                .text_color(if busy { theme.accent } else { text_2 }),
        );

    div()
        .ml_auto()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .flex_none()
        .child(dash_control)
        .child(refresh_btn)
        .into_any_element()
}

pub fn offline_banner(
    snapshot: Option<&Snapshot>,
    model_entity: Entity<AppModel>,
    theme: &Theme,
) -> Option<Div> {
    if snapshot.and_then(|s| s.daemon.as_ref()).is_some() {
        return None;
    }

    // Check the binary directly too, so the install prompt shows on first
    // launch before any snapshot exists (resolve_binary caches only hits).
    let missing = cli::resolve_binary().is_none()
        || snapshot
            .map(Snapshot::has_missing_binary_error)
            .unwrap_or(false);

    let warn = theme.warn;
    let warn_bg = theme.warn_bg;
    let warn_border = theme.warn_border;
    let text_1 = theme.text_1;
    let bg = theme.bg;
    let btn_bg = theme.btn_bg;
    let btn_hover = theme.btn_hover;
    let btn_border = theme.btn_border;

    let body = if missing {
        let docs_entity = model_entity.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_1)
                    .child("gortex is not installed"),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(text_1)
                    .opacity(0.82)
                    .child("Install it, then reopen this popover."),
            )
            .child(
                div().mt(px(5.0)).flex().flex_row().gap(px(6.0)).child(
                    div()
                        .id("banner-docs")
                        .h(px(22.0))
                        .px(px(9.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(btn_border)
                        .bg(btn_bg)
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_1)
                        .cursor_pointer()
                        .hover(move |h| h.bg(btn_hover))
                        .on_click(move |_, _, cx| {
                            docs_entity.read(cx).open_docs();
                        })
                        .child("Open install docs"),
                ),
            )
    } else {
        let start_entity = model_entity.clone();
        let login_entity = model_entity.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(text_1)
                    .child("Daemon is not running"),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(text_1)
                    .opacity(0.82)
                    .child("The graph isn’t being served. Savings history is still readable."),
            )
            .child(
                div()
                    .mt(px(5.0))
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(
                        div()
                            .id("banner-start-daemon")
                            .h(px(22.0))
                            .px(px(9.0))
                            .rounded(px(5.0))
                            .bg(text_1)
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(bg)
                            .cursor_pointer()
                            .hover(|h| h.opacity(0.9))
                            .on_click(move |_, _, cx| {
                                start_entity.update(cx, |m, cx| {
                                    m.run_daemon_action(DaemonAction::Start, cx);
                                });
                            })
                            .child("Start daemon"),
                    )
                    .child(
                        div()
                            .id("banner-daemon-login")
                            .h(px(22.0))
                            .px(px(9.0))
                            .rounded(px(5.0))
                            .border_1()
                            .border_color(btn_border)
                            .bg(btn_bg)
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(text_1)
                            .cursor_pointer()
                            .hover(move |h| h.bg(btn_hover))
                            .on_click(move |_, _, cx| {
                                login_entity.update(cx, |m, cx| m.toggle_daemon_login_item(cx));
                            })
                            .child("Install login item"),
                    ),
            )
    };

    Some(
        div()
            .mx(px(14.0))
            .mt(px(2.0))
            .mb(px(10.0))
            .px(px(10.0))
            .py(px(9.0))
            .rounded(px(8.0))
            .flex_none()
            .bg(warn_bg)
            .border_1()
            .border_color(warn_border)
            .flex()
            .flex_row()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .mt(px(1.0))
                    .flex_none()
                    .child(svg().path(ICON_WARN).size(px(14.0)).text_color(warn)),
            )
            .child(body),
    )
}

pub fn footer_status(snapshot: Option<&Snapshot>, theme: &Theme) -> Div {
    let (dot_kind, text) = match snapshot.and_then(|s| s.daemon.as_ref()) {
        Some(d) => (
            DotKind::Ok,
            format!(
                "daemon up · {} · {} · {} sess.",
                format::duration(d.uptime_sec),
                format::bytes(d.memory_bytes),
                d.sessions
            ),
        ),
        None => (DotKind::Off, "offline · showing cache".to_string()),
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(status_dot(dot_kind, 6.0, theme))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(theme.text_2)
                .truncate()
                .whitespace_nowrap()
                .child(text),
        )
}

/// Footer sync button. Its icon spins while a refresh or sync is running.
fn sync_button(busy: bool, theme: &Theme, on_click: impl Fn(&mut App) + 'static) -> impl IntoElement {
    let fill = theme.fill;
    let text_1 = theme.text_1;
    let icon = svg()
        .path(ICON_SYNC)
        .size(px(13.0))
        .text_color(if busy { text_1 } else { theme.text_2 });
    let icon: AnyElement = if busy {
        icon.with_animation(
            "foot-sync-spin",
            Animation::new(Duration::from_millis(900)).repeat(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
    } else {
        icon.into_any_element()
    };
    div()
        .id("foot-sync")
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .flex_none()
        .hover(move |s| s.bg(fill).text_color(text_1))
        .on_click(move |_, _, cx| on_click(cx))
        .child(icon)
}

pub fn footer_bar(
    snapshot: Option<&Snapshot>,
    model_entity: Entity<AppModel>,
    settings_mode: bool,
    busy: bool,
    theme: &Theme,
) -> Div {
    let right: AnyElement = if settings_mode {
        let docs_entity = model_entity.clone();
        let btn_bg = theme.btn_bg;
        let btn_hover = theme.btn_hover;
        let btn_border = theme.btn_border;
        let text_1 = theme.text_1;
        div()
            .id("foot-docs")
            .h(px(20.0))
            .px(px(9.0))
            .rounded(px(5.0))
            .border_1()
            .border_color(btn_border)
            .bg(btn_bg)
            .flex()
            .items_center()
            .text_size(px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_1)
            .cursor_pointer()
            .hover(move |h| h.bg(btn_hover))
            .on_click(move |_, _, cx| {
                docs_entity.read(cx).open_docs();
            })
            .child("Docs")
            .into_any_element()
    } else {
        let sync_entity = model_entity.clone();
        let settings_entity = model_entity.clone();
        let quit_entity = model_entity.clone();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .flex_none()
            .child(sync_button(busy, theme, move |cx| {
                sync_entity.update(cx, |m, cx| m.sync_now(cx));
            }))
            .child(icon_button(
                "foot-settings",
                ICON_GEAR,
                13.0,
                theme,
                move |cx| {
                    settings_entity.update(cx, |m, cx| m.open_settings(cx));
                },
            ))
            .child(icon_button(
                "foot-quit",
                ICON_POWER,
                13.0,
                theme,
                move |cx| {
                    quit_entity.update(cx, |m, cx| m.quit(cx));
                },
            ))
            .into_any_element()
    };

    div()
        .flex_none()
        .border_t_1()
        .border_color(theme.hair)
        .pt(px(7.0))
        .pr(px(8.0))
        .pb(px(8.0))
        .pl(px(14.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(footer_status(snapshot, theme))
        .child(right)
}

pub fn toggle_switch(
    id: impl Into<SharedString>,
    on: bool,
    theme: &Theme,
    on_toggle: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    let track_bg = if on { theme.switch_on } else { theme.track };
    let knob_left = if on { 14.0 } else { 2.0 };

    div()
        .id(id.into())
        .w(px(30.0))
        .h(px(18.0))
        .rounded_full()
        .bg(track_bg)
        .relative()
        .cursor_pointer()
        .flex_none()
        .on_click(move |_, _, cx| on_toggle(cx))
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(knob_left))
                .w(px(14.0))
                .h(px(14.0))
                .rounded_full()
                .bg(gpui::white())
                .shadow_sm(),
        )
}

pub fn toast_overlay(toast: Option<&ToastMessage>, theme: &Theme) -> Option<Div> {
    let toast = toast?;
    let border = if toast.is_error {
        theme.danger_border
    } else {
        theme.toast_border
    };

    let mut box_el = div()
        .absolute()
        .left(px(12.0))
        .right(px(12.0))
        .bottom(px(48.0))
        .px(px(10.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(theme.toast_bg)
        .border_1()
        .border_color(border)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.toast_text)
                .child(toast.message.clone()),
        );

    if !toast.detail.is_empty() {
        box_el = box_el.child(
            div()
                .text_size(px(10.0))
                .text_color(theme.toast_detail)
                .child(toast.detail.clone()),
        );
    }

    Some(box_el)
}
