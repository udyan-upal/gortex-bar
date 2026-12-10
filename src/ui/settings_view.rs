use crate::format;
use crate::settings::SettingsPatch;
use crate::ui::app_model::{AppModel, SettingsSelect};
use crate::ui::assets::{ICON_BACK, ICON_CHEVRON_DOWN};
use crate::ui::components::{footer_bar, header_bar, icon_button, toggle_switch};
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{AnyElement, Div, Entity, FontWeight, SharedString, div, px, svg};
use std::cmp::Ordering;

fn refresh_label(ms: u64) -> &'static str {
    match ms {
        5_000 => "5 seconds",
        15_000 => "15 seconds",
        60_000 => "60 seconds",
        _ => "5 seconds",
    }
}

fn idle_label(ms: u64) -> &'static str {
    match ms {
        60_000 => "1 minute",
        300_000 => "5 minutes",
        900_000 => "15 minutes",
        1_800_000 => "30 minutes",
        0 => "Never",
        _ => "5 minutes",
    }
}

fn setting_row(
    title: &str,
    hint: &str,
    control: AnyElement,
    is_last: bool,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(6.0))
        .py(px(8.0))
        .min_h(px(40.0))
        .when(!is_last, |el| el.border_b_1().border_color(theme.hair))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_1)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(10.0))
                        .text_color(theme.text_3)
                        .child(hint.to_string()),
                ),
        )
        .child(div().flex_none().child(control))
}

fn select_button(
    id: &'static str,
    label: String,
    kind: SettingsSelect,
    model_entity: Entity<AppModel>,
    theme: &Theme,
) -> AnyElement {
    let btn_bg = theme.btn_bg;
    let btn_hover = theme.btn_hover;
    let btn_border = theme.btn_border;
    let text_1 = theme.text_1;
    let text_2 = theme.text_2;

    div()
        .id(id)
        .h(px(22.0))
        .max_w(px(150.0))
        .px(px(7.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(btn_border)
        .bg(btn_bg)
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .hover(move |h| h.bg(btn_hover))
        .on_click(move |_, _, cx| {
            model_entity.update(cx, |m, cx| m.toggle_select(kind, cx));
        })
        .child(
            div()
                .text_size(px(10.5))
                .text_color(text_1)
                .truncate()
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            svg()
                .path(ICON_CHEVRON_DOWN)
                .size(px(11.0))
                .text_color(text_2)
                .flex_none(),
        )
        .into_any_element()
}

fn dropdown_menu(
    model: &AppModel,
    select: SettingsSelect,
    model_entity: Entity<AppModel>,
    theme: &Theme,
) -> impl IntoElement {
    let (title, top_px, items): (&str, f32, Vec<(String, bool, SettingsPatch)>) = match select {
        SettingsSelect::Interval => (
            "Refresh interval",
            86.0,
            vec![
                (
                    "5 seconds".into(),
                    model.settings.refresh_ms == 5_000,
                    SettingsPatch {
                        refresh_ms: Some(5_000),
                        ..Default::default()
                    },
                ),
                (
                    "15 seconds".into(),
                    model.settings.refresh_ms == 15_000,
                    SettingsPatch {
                        refresh_ms: Some(15_000),
                        ..Default::default()
                    },
                ),
                (
                    "60 seconds".into(),
                    model.settings.refresh_ms == 60_000,
                    SettingsPatch {
                        refresh_ms: Some(60_000),
                        ..Default::default()
                    },
                ),
            ],
        ),
        SettingsSelect::Model => {
            let price_map = model
                .snapshot
                .as_ref()
                .and_then(|s| s.savings.as_ref())
                .map(|s| &s.price);

            let mut models: Vec<String> = price_map
                .map(|p| {
                    let mut keys: Vec<String> = p.keys().cloned().collect();
                    keys.sort_by(|a, b| {
                        let pa = p.get(a).copied().unwrap_or(0.0);
                        let pb = p.get(b).copied().unwrap_or(0.0);
                        pb.partial_cmp(&pa).unwrap_or(Ordering::Equal)
                    });
                    keys
                })
                .unwrap_or_default();

            if !model.settings.cost_model.is_empty()
                && !models.contains(&model.settings.cost_model)
            {
                models.insert(0, model.settings.cost_model.clone());
            }

            let opts = models
                .into_iter()
                .map(|m| {
                    let rate = price_map.and_then(|p| p.get(&m).copied()).unwrap_or(0.0);
                    let rate_lbl = format::price_label(rate);
                    let display = if rate_lbl.is_empty() {
                        format::model_name(&m)
                    } else {
                        format!("{} · {}", format::model_name(&m), rate_lbl)
                    };
                    let selected = m == model.settings.cost_model;
                    (
                        display,
                        selected,
                        SettingsPatch {
                            cost_model: Some(m),
                            ..Default::default()
                        },
                    )
                })
                .collect();
            ("Fallback model", 132.0, opts)
        }
        SettingsSelect::DashboardIdle => (
            "Dashboard idle stop",
            178.0,
            vec![
                (
                    "1 minute".into(),
                    model.settings.dashboard_idle_ms == 60_000,
                    SettingsPatch {
                        dashboard_idle_ms: Some(60_000),
                        ..Default::default()
                    },
                ),
                (
                    "5 minutes".into(),
                    model.settings.dashboard_idle_ms == 300_000,
                    SettingsPatch {
                        dashboard_idle_ms: Some(300_000),
                        ..Default::default()
                    },
                ),
                (
                    "15 minutes".into(),
                    model.settings.dashboard_idle_ms == 900_000,
                    SettingsPatch {
                        dashboard_idle_ms: Some(900_000),
                        ..Default::default()
                    },
                ),
                (
                    "30 minutes".into(),
                    model.settings.dashboard_idle_ms == 1_800_000,
                    SettingsPatch {
                        dashboard_idle_ms: Some(1_800_000),
                        ..Default::default()
                    },
                ),
                (
                    "Never".into(),
                    model.settings.dashboard_idle_ms == 0,
                    SettingsPatch {
                        dashboard_idle_ms: Some(0),
                        ..Default::default()
                    },
                ),
            ],
        ),
    };

    let backdrop_entity = model_entity.clone();
    let fill_hover = theme.fill_hover;
    let text_1 = theme.text_1;
    let text_2 = theme.text_2;
    let accent = theme.accent;

    let mut list = div()
        .id("select-dropdown-scroll")
        .max_h(px(200.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(4.0))
        .gap(px(1.0));

    for (idx, (label, selected, patch)) in items.into_iter().enumerate() {
        let entity = model_entity.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("select-opt-{idx}")))
                .px(px(8.0))
                .py(px(5.0))
                .rounded(px(5.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .cursor_pointer()
                .hover(move |h| h.bg(fill_hover))
                .on_click(move |_, _, cx| {
                    let p = patch.clone();
                    entity.update(cx, |m, cx| m.update_settings(p, cx));
                })
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if selected { text_1 } else { text_2 })
                        .truncate()
                        .whitespace_nowrap()
                        .child(label),
                )
                .when(selected, |el| {
                    el.child(
                        div()
                            .w(px(5.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(accent)
                            .flex_none(),
                    )
                }),
        );
    }

    div()
        .id("select-backdrop")
        .absolute()
        .inset_0()
        .on_click(move |_, _, cx| {
            backdrop_entity.update(cx, |m, cx| m.close_select(cx));
        })
        .child(
            div()
                .id("select-popover")
                .absolute()
                .top(px(top_px))
                .right(px(14.0))
                .w(px(210.0))
                .rounded(px(8.0))
                .bg(theme.popup_bg)
                .border_1()
                .border_color(theme.btn_border)
                .shadow_lg()
                .flex()
                .flex_col()
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .px(px(10.0))
                        .pt(px(6.0))
                        .pb(px(3.0))
                        .text_size(px(9.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_3)
                        .child(title.to_uppercase()),
                )
                .child(list),
        )
}

fn edit_prices_button(model_entity: Entity<AppModel>, theme: &Theme) -> AnyElement {
    let btn_hover = theme.btn_hover;
    div()
        .id("set-prices")
        .h(px(22.0))
        .px(px(9.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(theme.btn_border)
        .bg(theme.btn_bg)
        .flex()
        .items_center()
        .text_size(px(10.5))
        .text_color(theme.text_1)
        .cursor_pointer()
        .hover(move |h| h.bg(btn_hover))
        .on_click(move |_, _, cx| {
            model_entity.update(cx, |m, cx| m.open_prices_file(cx));
        })
        .child("Edit…")
        .into_any_element()
}

pub fn render_settings(model: &AppModel, model_entity: Entity<AppModel>, theme: &Theme) -> Div {
    let snap = model.snapshot.as_ref();
    let price_map = snap
        .and_then(|s| s.savings.as_ref())
        .map(|s| &s.price);

    let current_model_id = &model.settings.cost_model;
    let current_rate = price_map
        .and_then(|p| p.get(current_model_id).copied())
        .unwrap_or(0.0);
    let current_rate_lbl = format::price_label(current_rate);
    let current_model_label = if current_rate_lbl.is_empty() {
        format::model_name(current_model_id)
    } else {
        format!("{} · {}", format::model_name(current_model_id), current_rate_lbl)
    };

    let back_entity = model_entity.clone();
    let header_left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .flex_1()
        .min_w_0()
        .child(icon_button(
            "settings-back",
            ICON_BACK,
            14.0,
            theme,
            move |cx| {
                back_entity.update(cx, |m, cx| m.go_back(cx));
            },
        ))
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_1)
                .child("Settings"),
        )
        .into_any_element();

    let daemon_login_entity = model_entity.clone();
    let launch_login_entity = model_entity.clone();
    let warn_stale_entity = model_entity.clone();
    let launch_enabled = model.settings.launch_at_login;
    let warn_stale_enabled = model.settings.warn_stale;

    let version_str = snap
        .and_then(|s| s.daemon.as_ref())
        .map(|d| d.version.as_str())
        .filter(|v| !v.is_empty())
        .unwrap_or("daemon offline");
    let footnote = format!("{version_str} · {}", model.binary_path);

    let mut root = div()
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .child(header_bar(header_left, None))
        .child(
            div()
                .id("settings-scroll")
                .px(px(8.0))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(setting_row(
                    "Refresh",
                    "Also refreshes on every open",
                    select_button(
                        "set-interval",
                        refresh_label(model.settings.refresh_ms).to_string(),
                        SettingsSelect::Interval,
                        model_entity.clone(),
                        theme,
                    ),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Fallback model",
                    "Prices calls with no recorded model",
                    select_button(
                        "set-model",
                        current_model_label,
                        SettingsSelect::Model,
                        model_entity.clone(),
                        theme,
                    ),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Model prices",
                    "Override $/M per model in prices.json",
                    edit_prices_button(model_entity.clone(), theme),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Dashboard idle stop",
                    "Auto-stop server when unused",
                    select_button(
                        "set-idle",
                        idle_label(model.settings.dashboard_idle_ms).to_string(),
                        SettingsSelect::DashboardIdle,
                        model_entity.clone(),
                        theme,
                    ),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Start daemon at login",
                    "launchd · gortex daemon install-service",
                    toggle_switch(
                        "set-daemon-login",
                        model.service_installed,
                        theme,
                        move |cx| {
                            daemon_login_entity.update(cx, |m, cx| m.toggle_daemon_login_item(cx));
                        },
                    )
                    .into_any_element(),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Start menu bar at login",
                    "This app",
                    toggle_switch(
                        "set-launch-login",
                        launch_enabled,
                        theme,
                        move |cx| {
                            launch_login_entity.update(cx, |m, cx| {
                                m.update_settings(
                                    SettingsPatch {
                                        launch_at_login: Some(!launch_enabled),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            });
                        },
                    )
                    .into_any_element(),
                    false,
                    theme,
                ))
                .child(setting_row(
                    "Warn when a repo is stale",
                    "Amber dot in the list",
                    toggle_switch(
                        "set-warn-stale",
                        warn_stale_enabled,
                        theme,
                        move |cx| {
                            warn_stale_entity.update(cx, |m, cx| {
                                m.update_settings(
                                    SettingsPatch {
                                        warn_stale: Some(!warn_stale_enabled),
                                        ..Default::default()
                                    },
                                    cx,
                                );
                            });
                        },
                    )
                    .into_any_element(),
                    true,
                    theme,
                )),
        )
        .child(
            div()
                .px(px(14.0))
                .pt(px(6.0))
                .pb(px(8.0))
                .text_size(px(9.5))
                .text_color(theme.text_3)
                .truncate()
                .whitespace_nowrap()
                .flex_none()
                .child(footnote),
        )
        .child(footer_bar(snap, model_entity.clone(), true, model.busy, theme));

    if let Some(open_sel) = model.open_select {
        root = root.child(dropdown_menu(model, open_sel, model_entity, theme));
    }

    root
}
