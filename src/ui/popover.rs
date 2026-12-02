use crate::ui::app_model::{ActiveView, AppModel};
use crate::ui::components::toast_overlay;
use crate::ui::overview::render_overview;
use crate::ui::repo_detail::render_repo_detail;
use crate::ui::settings_view::render_settings;
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{
    Context, Entity, FocusHandle, KeyDownEvent, Render, Subscription, Window, div, px,
};
use std::rc::Rc;

/// Root GPUI view mounted inside the macOS menu bar popover window.
pub struct PopoverView {
    model: Entity<AppModel>,
    focus_handle: FocusHandle,
    theme: Theme,
    on_blur: Rc<dyn Fn(&mut Window, &mut gpui::App)>,
    on_dismiss: Rc<dyn Fn(&mut Window, &mut gpui::App)>,
    _subscriptions: Vec<Subscription>,
}

impl PopoverView {
    pub fn new(
        model: Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_blur: Rc<dyn Fn(&mut Window, &mut gpui::App)>,
        on_dismiss: Rc<dyn Fn(&mut Window, &mut gpui::App)>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window);

        let theme = Theme::for_appearance(window.appearance());
        let mut subscriptions = Vec::new();

        subscriptions.push(cx.observe(&model, |_this, _model, cx| {
            cx.notify();
        }));

        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.theme = Theme::for_appearance(window.appearance());
            cx.notify();
        }));

        let on_blur_cb = on_blur.clone();
        subscriptions.push(cx.observe_window_activation(window, move |_this, window, cx| {
            if !window.is_window_active() {
                on_blur_cb(window, cx);
            }
        }));

        Self {
            model,
            focus_handle,
            theme,
            on_blur,
            on_dismiss,
            _subscriptions: subscriptions,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key == "escape" {
            let had_select = self.model.read(cx).open_select.is_some();
            if had_select {
                self.model.update(cx, |m, cx| m.close_select(cx));
            } else {
                (self.on_dismiss)(window, cx);
            }
            return;
        }
        if event.keystroke.modifiers.platform && event.keystroke.key == "q" {
            self.model.update(cx, |m, cx| m.quit(cx));
        }
        let _ = &self.on_blur;
    }
}

impl Render for PopoverView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model_ref = self.model.read(cx);
        let theme = self.theme;

        let content = match &model_ref.view {
            ActiveView::Overview => render_overview(model_ref, self.model.clone(), &theme),
            ActiveView::Repo(path) => {
                render_repo_detail(model_ref, path, self.model.clone(), &theme)
            }
            ActiveView::Settings => render_settings(model_ref, self.model.clone(), &theme),
        };

        let mut shell = div()
            .id("gortex-popover-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .relative()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.bg)
            .border_1()
            .border_color(theme.hair)
            .rounded(px(12.0))
            .overflow_hidden()
            .font_family(".SystemUIFont")
            .text_color(theme.text_1)
            .child(content);

        if let Some(toast_el) = toast_overlay(model_ref.toast.as_ref(), &theme) {
            shell = shell.child(toast_el);
        }

        shell
    }
}
