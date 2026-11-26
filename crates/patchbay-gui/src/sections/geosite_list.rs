use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme, Sizable, WindowExt as _,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::Scrollbar,
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use patchbay_core::engine::TunnelEngine as _;
use patchbay_core::engine::singbox::Singbox;
use patchbay_core::geosite;

const LIST_HEIGHT: Pixels = px(400.);
const LIST_OVERDRAW: Pixels = px(200.);

pub(crate) fn open_geosite_list(tag: String, window: &mut Window, cx: &mut App) {
    let dialog = cx.new(|cx| GeositeListDialog::new(tag.clone(), window, cx));
    let focused = Cell::new(false);

    window.open_alert_dialog(cx, {
        let dialog = dialog.clone();
        move |alert, window, cx| {
            if !focused.replace(true) {
                let handle = dialog.read(cx).filter.focus_handle(cx);
                handle.focus(window, cx);
            }
            alert
                .title(geosite::rule_set_tag(&tag))
                .description("Values in the sing-geosite list")
                .ok_text("Close")
                .child(dialog.clone())
        }
    });
}

enum Load {
    Loading,
    Ready,
    Failed(SharedString),
}

struct GeositeListDialog {
    tag: String,
    entries: Rc<Vec<geosite::RuleSetValue>>,
    filtered: Rc<Vec<usize>>,
    list: ListState,
    filter: Entity<InputState>,
    _filter_subscription: Subscription,
    load: Load,
    _task: Option<Task<()>>,
}

impl GeositeListDialog {
    fn new(tag: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter values"));
        let filter_subscription = cx.subscribe(&filter, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.apply_filter(cx);
            }
        });
        let mut dialog = Self {
            tag,
            entries: Rc::new(Vec::new()),
            filtered: Rc::new(Vec::new()),
            list: ListState::new(0, ListAlignment::Top, LIST_OVERDRAW),
            filter,
            _filter_subscription: filter_subscription,
            load: Load::Loading,
            _task: None,
        };
        dialog.start(cx);
        dialog
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        self.entries = Rc::new(Vec::new());
        self.filtered = Rc::new(Vec::new());
        self.list.reset(0);
        cx.notify();

        let tag = self.tag.clone();
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let Some(binary) = Singbox.resolve_binary() else {
                        return Err("sing-box is not installed".to_string());
                    };
                    geosite::decompile_rule_set(&tag, &binary).map_err(|error| format!("{error:#}"))
                })
                .await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(entries) => {
                    this.entries = Rc::new(entries);
                    this.load = Load::Ready;
                    this.apply_filter(cx);
                }
                Err(error) => {
                    this.load = Load::Failed(error.into());
                    cx.notify();
                }
            });
        }));
    }

    fn apply_filter(&mut self, cx: &mut Context<Self>) {
        let query = self.filter.read(cx).value().trim().to_string();
        let filtered = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| contains_ignore_ascii_case(&entry.value, &query))
            .map(|(ix, _)| ix)
            .collect();
        self.filtered = Rc::new(filtered);
        self.list.reset(self.filtered.len());
        cx.notify();
    }
}

impl Render for GeositeListDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let shown = self.filtered.len();
        let total = self.entries.len();
        let entries = self.entries.clone();
        let filtered = self.filtered.clone();
        let ready = matches!(&self.load, Load::Ready);

        let mut root = v_flex().w_full().gap_3().child(
            h_flex()
                .gap_3()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&self.filter).cleanable(true).w_full()),
                )
                .when(ready, |this| {
                    this.child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .child(format!("{shown} of {total}")),
                    )
                }),
        );

        match &self.load {
            Load::Loading => {
                root = root.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Spinner::new().small())
                        .child(div().text_sm().text_color(muted).child("Loading the list…")),
                );
            }
            Load::Failed(error) => {
                root = root.child(
                    v_flex()
                        .gap_2()
                        .child(div().text_sm().text_color(danger).child(error.clone()))
                        .child(
                            Button::new("retry-geosite-list")
                                .ghost()
                                .small()
                                .label("Retry")
                                .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
                        ),
                );
            }
            Load::Ready if shown == 0 => {
                root = root.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("No matching values"),
                );
            }
            Load::Ready => {
                root = root.child(
                    div()
                        .relative()
                        .h(LIST_HEIGHT)
                        .w_full()
                        .child(
                            list(self.list.clone(), move |ix, _window, _cx| {
                                let Some(entry) =
                                    filtered.get(ix).and_then(|&entry_ix| entries.get(entry_ix))
                                else {
                                    return div().into_any_element();
                                };
                                h_flex()
                                    .w_full()
                                    .py_1()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_sm()
                                            .child(entry.value.clone()),
                                    )
                                    .child(Tag::secondary().small().child(entry.kind.label()))
                                    .into_any_element()
                            })
                            .size_full(),
                        )
                        .child(Scrollbar::vertical(&self.list)),
                );
            }
        }

        root
    }
}

fn contains_ignore_ascii_case(haystack: &str, needle: &str) -> bool {
    let needle = needle.as_bytes();
    needle.is_empty()
        || haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}
