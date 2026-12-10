use crate::format;
use crate::ui::app_model::AppModel;
use crate::ui::assets::ICON_BACK;
use crate::ui::components::{footer_bar, header_bar, icon_button};
use crate::ui::overview::render_overview;
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{Div, Entity, FontWeight, div, px};

fn stat_row(key: &str, value: String, suffix: Option<String>, theme: &Theme) -> Div {
    let mut val_el = div()
        .flex()
        .flex_row()
        .items_baseline()
        .gap(px(4.0))
        .min_w_0()
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_1)
                .truncate()
                .whitespace_nowrap()
                .child(value),
        );

    if let Some(sfx) = suffix {
        val_el = val_el.child(
            div()
                .text_size(px(10.5))
                .text_color(theme.text_3)
                .whitespace_nowrap()
                .child(sfx),
        );
    }

    div()
        .flex()
        .flex_row()
        .items_baseline()
        .justify_between()
        .gap(px(12.0))
        .py(px(8.0))
        .border_b_1()
        .border_color(theme.hair)
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.text_2)
                .flex_none()
                .child(key.to_string()),
        )
        .child(val_el)
}

pub fn render_repo_detail(
    model: &AppModel,
    repo_path: &str,
    model_entity: Entity<AppModel>,
    theme: &Theme,
) -> Div {
    let snap = model.snapshot.as_ref();
    let Some(row) = snap.and_then(|s| s.repos.iter().find(|r| r.path == repo_path)) else {
        return render_overview(model, model_entity, theme);
    };

    let stale_label = if row.missing {
        "folder missing"
    } else if row.stale {
        "stale"
    } else if row.indexed {
        "fresh"
    } else {
        "not indexed"
    };
    let confirm = model.confirm_untrack.as_deref() == Some(row.path.as_str());
    let online = snap.and_then(|s| s.daemon.as_ref()).is_some();
    let can_reindex = online && !row.missing;
    let remove_label = match (row.missing, confirm) {
        (true, true) => "Confirm remove",
        (true, false) => "Remove",
        (false, true) => "Confirm untrack",
        (false, false) => "Untrack",
    };
    let savings = snap.and_then(|s| s.savings.as_ref());
    let model_id = snap
        .map(|s| s.model.as_str())
        .filter(|m| !m.is_empty())
        .unwrap_or(&model.settings.cost_model);

    let back_entity = model_entity.clone();
    let header_left = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .flex_1()
        .min_w_0()
        .child(icon_button(
            "repo-back",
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
                .truncate()
                .whitespace_nowrap()
                .child(row.name.clone()),
        )
        .when(!row.branch.is_empty(), |el| {
            el.child(
                div()
                    .ml_auto()
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(4.0))
                    .bg(theme.fill)
                    .border_1()
                    .border_color(theme.hair)
                    .max_w(px(132.0))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_2)
                    .truncate()
                    .whitespace_nowrap()
                    .flex_none()
                    .child(row.branch.clone()),
            )
        })
        .into_any_element();

    let cost_label = if row.models.is_empty() {
        Some(format::model_name(model_id))
    } else {
        format::models_label(&row.models)
    };

    let sub_el = if row.calls > 0 {
        div()
            .mt(px(5.0))
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(3.0))
            .text_size(px(11.0))
            .text_color(theme.text_2)
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_1)
                    .opacity(0.85)
                    .child(format::pct(row.pct_saved)),
            )
            .child("of source reads ·")
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_1)
                    .opacity(0.85)
                    .child(format::usd(row.cost)),
            )
            .child("avoided")
            .when_some(cost_label, |el, label| {
                el.child(div().opacity(0.65).child(format!("@ {label}")))
            })
    } else {
        div()
            .mt(px(5.0))
            .text_size(px(11.0))
            .text_color(theme.text_2)
            .child("No gortex calls recorded for this repository yet.")
    };

    let share_val = match savings {
        Some(s) if s.saved > 0.0 => format::pct((row.saved / s.saved) * 100.0),
        _ => "—".to_string(),
    };
    let total_saved_sfx = format!(
        "of {}",
        savings
            .map(|s| format::compact(s.saved))
            .unwrap_or_else(|| "0".to_string())
    );
    let total_calls_sfx = format!(
        "of {}",
        format::num(savings.map(|s| s.calls).unwrap_or(0))
    );

    let btn_bg = theme.btn_bg;
    let btn_hover = theme.btn_hover;
    let btn_border = theme.btn_border;
    let text_1 = theme.text_1;
    let danger = theme.danger;
    let danger_bg = theme.danger_bg;
    let danger_border = theme.danger_border;

    let reindex_entity = model_entity.clone();
    let reveal_entity = model_entity.clone();
    let untrack_entity = model_entity.clone();

    div()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .child(header_bar(header_left, None))
        .child(
            div()
                .px(px(14.0))
                .pt(px(2.0))
                .flex_none()
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_3)
                        .child("TOKENS SAVED · ALL TIME"),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(25.0))
                        .line_height(px(27.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_1)
                        .child(if row.saved > 0.0 {
                            format::compact(row.saved)
                        } else {
                            "0".to_string()
                        }),
                )
                .child(sub_el),
        )
        .child(
            div()
                .id("repo-stats-scroll")
                .mx(px(14.0))
                .mt(px(6.0))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .child(stat_row(
                    "Indexed",
                    format::rel(row.last_indexed_at.as_deref()),
                    Some(format!("· {stale_label}")),
                    theme,
                ))
                .child(stat_row("Files", format::num(row.files), None, theme))
                .child(stat_row(
                    "Symbols / edges",
                    format::num(row.nodes),
                    Some(format!("/ {}", format::num(row.edges))),
                    theme,
                ))
                .child(stat_row(
                    "Graph size",
                    format::bytes(row.memory_bytes),
                    None,
                    theme,
                ))
                .child(stat_row(
                    "Calls",
                    format::num(row.calls),
                    Some(total_calls_sfx),
                    theme,
                ))
                .child(stat_row(
                    "Share of savings",
                    share_val,
                    Some(total_saved_sfx),
                    theme,
                ))
                .child(stat_row("Workspace", row.workspace.clone(), None, theme))
                .when(!row.models.is_empty(), |el| {
                    el.child(
                        div()
                            .pt(px(12.0))
                            .pb(px(2.0))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_3)
                            .child("AVOIDED COST BY MODEL · ALL TIME"),
                    )
                    .children(row.models.iter().map(|m| {
                        let mut name = format::model_name(&m.model);
                        if m.fallback {
                            name.push_str(" (no model recorded)");
                        }
                        let rate = match m.price_source.as_str() {
                            "free" => "free".to_string(),
                            "unpriced" => "no price".to_string(),
                            "estimate" => format!("{} est.", format::price_label(m.per_million)),
                            _ => format::price_label(m.per_million),
                        };
                        stat_row(
                            &name,
                            format::usd(m.usd),
                            Some(format!("{} · {}", format::compact(m.saved), rate)),
                            theme,
                        )
                    }))
                }),
        )
        .child(
            div()
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .flex_row()
                .gap(px(6.0))
                .flex_none()
                .child(
                    div()
                        .id("repo-reindex")
                        .flex_1()
                        .h(px(26.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(btn_border)
                        .bg(btn_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_1)
                        .when(!can_reindex, |el| el.opacity(0.45).cursor_default())
                        .when(can_reindex, |el| {
                            el.cursor_pointer().hover(move |h| h.bg(btn_hover))
                        })
                        .on_click(move |_, _, cx| {
                            if can_reindex {
                                reindex_entity.update(cx, |m, cx| m.reindex_current_repo(cx));
                            }
                        })
                        .child("Reindex"),
                )
                .child(
                    div()
                        .id("repo-reveal")
                        .flex_1()
                        .h(px(26.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(btn_border)
                        .bg(btn_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(text_1)
                        .cursor_pointer()
                        .hover(move |h| h.bg(btn_hover))
                        .on_click(move |_, _, cx| {
                            reveal_entity.update(cx, |m, _| m.reveal_current_repo());
                        })
                        .child("Reveal"),
                )
                .child(
                    div()
                        .id("repo-untrack")
                        .flex_1()
                        .h(px(26.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(if confirm { danger_border } else { btn_border })
                        .bg(if confirm { danger_bg } else { btn_bg })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if confirm { danger } else { text_1 })
                        .cursor_pointer()
                        .hover(move |h| h.bg(if confirm { danger_bg } else { btn_hover }))
                        .on_click(move |_, _, cx| {
                            untrack_entity.update(cx, |m, cx| m.untrack_current_repo(cx));
                        })
                        .child(remove_label),
                ),
        )
        .child(footer_bar(snap, model_entity, false, model.busy, theme))
}
