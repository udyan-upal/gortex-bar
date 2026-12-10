use crate::format;
use crate::gortex::models::{RepoRow, SavingsBucket};
use crate::ui::app_model::{AppModel, SavingsRange};
use crate::ui::components::{
    DotKind, brand_left, footer_bar, header_bar, offline_banner, overview_header_actions,
    status_dot,
};
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{Div, Entity, FontWeight, SharedString, div, px};

fn bucket_for<'a>(
    savings: Option<&'a crate::gortex::models::SavingsInfo>,
    range: SavingsRange,
) -> SavingsBucket {
    let Some(savings) = savings else {
        return SavingsBucket::default();
    };
    match range {
        SavingsRange::Today => savings.buckets.today.clone(),
        SavingsRange::Week => savings.buckets.week.clone(),
        SavingsRange::All => savings.buckets.all.clone(),
    }
}

fn repo_row(
    idx: usize,
    row: &RepoRow,
    warn_stale: bool,
    model_entity: Entity<AppModel>,
    theme: &Theme,
) -> impl IntoElement {
    let no_calls = row.calls == 0;
    let value = if no_calls {
        "—".to_string()
    } else {
        format::compact(row.saved)
    };
    let dot_kind = if row.missing {
        DotKind::Warn
    } else if !row.indexed {
        DotKind::Off
    } else if row.stale && warn_stale {
        DotKind::Warn
    } else {
        DotKind::Ok
    };

    let mut meta_parts = Vec::new();
    if row.missing {
        meta_parts.push("folder missing · open to remove".to_string());
    }
    if row.files > 0 {
        meta_parts.push(format!("{} files", format::num(row.files)));
    }
    if row.nodes > 0 {
        meta_parts.push(format!("{} nodes", format::compact(row.nodes as f64)));
    }
    if no_calls {
        meta_parts.push("no calls yet".to_string());
    } else {
        meta_parts.push(format!(
            "{} {}",
            format::num(row.calls),
            if row.calls == 1 { "call" } else { "calls" }
        ));
    }
    let meta = meta_parts.join(" · ");
    let cost_line = row.models.first().filter(|_| !no_calls).map(|main| {
        let more = row.models.iter().filter(|m| m.saved > 0.0).count().saturating_sub(1);
        let mut line = format!(
            "{} avoided · {}",
            format::usd(row.cost),
            format::model_name(&main.model)
        );
        if more > 0 {
            line.push_str(&format!(" +{more}"));
        }
        line
    });

    let bar_pct = if row.saved > 0.0 {
        (row.share * 100.0).round().clamp(2.0, 100.0)
    } else {
        0.0
    };
    let bar_w = 54.0 * (bar_pct / 100.0);

    let path = row.path.clone();
    let fill_hover = theme.fill_hover;

    div()
        .id(SharedString::from(format!("repo-row-{idx}")))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(9.0))
        .px(px(8.0))
        .py(px(7.0))
        .min_h(px(44.0))
        .flex_none()
        .rounded(px(7.0))
        .cursor_pointer()
        .when(no_calls, |el| el.opacity(0.55))
        .hover(move |h| h.bg(fill_hover))
        .on_click(move |_, _, cx| {
            let p = path.clone();
            model_entity.update(cx, |m, cx| m.open_repo(p, cx));
        })
        .child(status_dot(dot_kind, 6.0, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_1)
                        .truncate()
                        .whitespace_nowrap()
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(10.5))
                        .text_color(theme.text_3)
                        .truncate()
                        .whitespace_nowrap()
                        .child(meta),
                )
                .when_some(cost_line, |el, line| {
                    el.child(
                        div()
                            .mt(px(1.0))
                            .text_size(px(10.5))
                            .text_color(theme.text_3)
                            .truncate()
                            .whitespace_nowrap()
                            .child(line),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .min_w(px(58.0))
                .flex_none()
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(if no_calls || row.saved == 0.0 {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::SEMIBOLD
                        })
                        .text_color(if no_calls || row.saved == 0.0 {
                            theme.text_3
                        } else {
                            theme.text_1
                        })
                        .child(value),
                )
                .child(
                    div()
                        .mt(px(5.0))
                        .w(px(54.0))
                        .h(px(3.0))
                        .rounded(px(2.0))
                        .bg(theme.track)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(px(bar_w as f32))
                                .rounded(px(2.0))
                                .bg(theme.accent),
                        ),
                ),
        )
}

pub fn render_overview(model: &AppModel, model_entity: Entity<AppModel>, theme: &Theme) -> Div {
    let snap = model.snapshot.as_ref();
    let savings = snap.and_then(|s| s.savings.as_ref());
    let bucket = bucket_for(savings, model.range);
    let model_id = snap
        .map(|s| s.model.as_str())
        .filter(|m| !m.is_empty())
        .unwrap_or(&model.settings.cost_model);
    // With the ledger read, each call is priced at its own model; otherwise every
    // token is priced at the fallback model, as gortex reports it.
    let attributed = savings.is_some_and(|s| !s.buckets.all.models.is_empty());
    let (cost, cost_label) = if attributed {
        (bucket.usd, format::models_label(&bucket.models))
    } else {
        (
            bucket.cost.get(model_id).copied().unwrap_or(0.0),
            Some(format::model_name(model_id)),
        )
    };

    let repos = snap.map(|s| s.repos.as_slice()).unwrap_or(&[]);
    let stale_count = repos.iter().filter(|r| r.stale && !r.missing).count();
    let daemon_online = snap.and_then(|s| s.daemon.as_ref()).is_some();

    let hero_value = if savings.is_some() {
        format::compact(bucket.saved)
    } else {
        "—".to_string()
    };

    let sub_el = if savings.is_some() {
        div()
            .mt(px(6.0))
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
                    .child(format::pct(bucket.pct)),
            )
            .child("of source reads ·")
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_1)
                    .opacity(0.85)
                    .child(format::usd(cost)),
            )
            .child("avoided")
            .when_some(cost_label, |el, label| {
                el.child(div().opacity(0.65).child(format!("@ {label}")))
            })
    } else {
        div()
            .mt(px(6.0))
            .text_size(px(11.0))
            .text_color(theme.text_2)
            .child("waiting for gortex…")
    };

    let seg_buttons = [SavingsRange::Today, SavingsRange::Week, SavingsRange::All]
        .into_iter()
        .map(|r| {
            let active = r == model.range;
            let entity = model_entity.clone();
            let text_1 = theme.text_1;
            let text_2 = theme.text_2;
            let seg_on = theme.seg_on;
            div()
                .id(SharedString::from(format!("seg-{:?}", r)))
                .flex_1()
                .h(px(22.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .when(active, |el| el.bg(seg_on).text_color(text_1).shadow_sm())
                .when(!active, |el| {
                    el.text_color(text_2).hover(move |h| h.text_color(text_1))
                })
                .on_click(move |_, _, cx| {
                    entity.update(cx, |m, cx| m.set_range(r, cx));
                })
                .child(r.label())
        });

    let mut list_el = div()
        .id("overview-repo-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(6.0))
        .pb(px(4.0))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .px(px(8.0))
                .pt(px(2.0))
                .pb(px(6.0))
                .child(
                    div()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_3)
                        .child("BY REPOSITORY · ALL TIME"),
                )
                .child(div().text_size(px(10.5)).text_color(theme.text_3).child(
                    savings
                        .map(|s| format!("{} calls", format::num(s.calls)))
                        .unwrap_or_default(),
                )),
        );

    if repos.is_empty() {
        list_el = list_el.child(
            div()
                .px(px(20.0))
                .py(px(26.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_1)
                        .child("No repositories tracked"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_2)
                        .child("Run `gortex track <path>` in a terminal, then hit Sync."),
                ),
        );
    } else {
        for (idx, row) in repos.iter().enumerate() {
            list_el = list_el.child(repo_row(
                idx,
                row,
                model.settings.warn_stale,
                model_entity.clone(),
                theme,
            ));
        }
    }

    if stale_count > 0 && model.settings.warn_stale {
        list_el = list_el.child(
            div()
                .px(px(8.0))
                .pt(px(6.0))
                .pb(px(2.0))
                .text_size(px(10.0))
                .text_color(theme.warn)
                .child(format!(
                    "{stale_count} repo{} stale — open one and reindex.",
                    if stale_count > 1 { "s" } else { "" }
                )),
        );
    }

    let mut root = div()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .child(header_bar(
            brand_left(snap, theme),
            Some(overview_header_actions(
                model_entity.clone(),
                model.opening_dashboard,
                model.dashboard_running,
                model.busy,
                theme,
            )),
        ));

    if let Some(banner) = offline_banner(snap, model_entity.clone(), theme) {
        root = root.child(banner);
    }

    root.child(
        div()
            .px(px(14.0))
            .pt(px(6.0))
            .pb(px(10.0))
            .flex_none()
            .when(!daemon_online, |el| el.opacity(0.62))
            .child(
                div()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_3)
                    .child(format!(
                        "TOKENS SAVED · {}",
                        model.range.label().to_uppercase()
                    )),
            )
            .child(
                div()
                    .mt(px(4.0))
                    .text_size(px(31.0))
                    .line_height(px(33.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_1)
                    .child(hero_value),
            )
            .child(sub_el),
    )
    .child(
        div()
            .mx(px(14.0))
            .mt(px(6.0))
            .mb(px(10.0))
            .p(px(2.0))
            .rounded(px(7.0))
            .bg(theme.fill)
            .border_1()
            .border_color(theme.hair)
            .flex()
            .flex_row()
            .gap(px(2.0))
            .flex_none()
            .children(seg_buttons),
    )
    .child(list_el)
    .child(footer_bar(snap, model_entity, false, model.busy, theme))
}
