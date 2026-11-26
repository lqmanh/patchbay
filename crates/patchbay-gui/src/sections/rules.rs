use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme, Icon, IconName, Sizable, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    select::{SearchableVec, Select, SelectState},
    spinner::Spinner,
    switch::Switch,
    tag::Tag,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

use patchbay_core::domains::{self, DomainRule, RuleKind};
use patchbay_core::geosite;

use crate::app::AppShell;
use crate::sections::geosite_list::open_geosite_list;
use crate::selects::LabeledItem;
use crate::state::{AppState, GeositeIndex};
use crate::widgets::{empty_state, scroll_list, searchable_select, select, separated_rows};

impl AppShell {
    pub(crate) fn rules_section(&mut self, cx: &mut Context<Self>) -> impl IntoElement + 'static {
        let rules = self.state.read(cx).config.domains.clone();
        let geosite_index = self.state.read(cx).geosite_index.clone();
        let muted = cx.theme().muted_foreground;

        let add_rule = {
            let state = self.state.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                open_rule_dialog(state.clone(), None, window, cx)
            }
        };

        let actions = h_flex().gap_2().child(
            Button::new("add-rule")
                .primary()
                .small()
                .icon(IconName::Plus)
                .label("Add rule")
                .on_click(add_rule.clone()),
        );

        let body = if rules.is_empty() {
            empty_state(
                IconName::Globe,
                "No rules yet",
                "Add a rule to route traffic through the tunnel.",
                Some(
                    Button::new("add-rule-empty")
                        .outline()
                        .label("Add rule")
                        .on_click(add_rule)
                        .into_any_element(),
                ),
            )
        } else {
            let rows = separated_rows(
                cx,
                rules.into_iter().enumerate().map(|(ix, rule)| {
                    let not_found = rule.kind == RuleKind::Geosite
                        && matches!(&geosite_index, GeositeIndex::Ready(names) if !geosite::is_known(names, &rule.value));
                    let view_tag = (rule.kind == RuleKind::Geosite).then(|| rule.value.clone());
                    let rule = Rc::new(rule);
                    let enabled = rule.enabled;
                    let toggle = rule.clone();
                    let edit = rule.clone();
                    let delete = rule.clone();
                    h_flex()
                        .id(ElementId::named_usize("rule", ix))
                        .w_full()
                        .px_6()
                        .py_2()
                        .gap_3()
                        .items_center()
                        .child(
                            Switch::new(ElementId::named_usize("rule-enabled", ix))
                                .checked(enabled)
                                .on_change(cx.listener(move |this, _, _, cx| {
                                    let id = toggle.id.clone();
                                    this.state
                                        .update(cx, |state, cx| state.toggle_rule(&id, cx));
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .when(!enabled, |this| this.text_color(muted))
                                .child(rule.value.clone()),
                        )
                        .when(not_found, |this| {
                            this.child(Tag::warning().small().child("Not found"))
                        })
                        .child(kind_tag(rule.kind))
                        .child(
                            Button::new(ElementId::named_usize("rule-menu", ix))
                                .ghost()
                                .small()
                                .icon(IconName::EllipsisVertical)
                                .tooltip("More actions")
                                .dropdown_menu({
                                    let state = self.state.clone();
                                    let view_tag = view_tag.clone();
                                    move |menu, _, _| {
                                        menu.item(PopupMenuItem::new("Edit").on_click({
                                            let state = state.clone();
                                            let rule = edit.clone();
                                            move |_, window, cx| {
                                                open_rule_dialog(
                                                    state.clone(),
                                                    Some((*rule).clone()),
                                                    window,
                                                    cx,
                                                )
                                            }
                                        }))
                                        .when_some(view_tag.clone(), |menu, tag| {
                                            menu.item(PopupMenuItem::new("View list").on_click(
                                                move |_, window, cx| {
                                                    open_geosite_list(tag.clone(), window, cx)
                                                },
                                            ))
                                        })
                                        .separator()
                                        .item(
                                            PopupMenuItem::new("Delete")
                                                .icon(IconName::Delete)
                                                .on_click({
                                                    let state = state.clone();
                                                    let rule = delete.clone();
                                                    move |_, window, cx| {
                                                        confirm_delete(
                                                            state.clone(),
                                                            (*rule).clone(),
                                                            window,
                                                            cx,
                                                        )
                                                    }
                                                }),
                                        )
                                    }
                                }),
                        )
                        .into_any_element()
                }),
            );

            scroll_list("rules-list", &self.rules_scroll, rows)
        };

        self.page(
            "Rules",
            "Choose what goes through the tunnel",
            actions,
            body,
            cx,
        )
    }
}

fn kind_tag(kind: RuleKind) -> AnyElement {
    match kind {
        RuleKind::Domain => Tag::secondary().small().child("domain").into_any_element(),
        RuleKind::Regex => Tag::info().small().child("regex").into_any_element(),
        RuleKind::Geosite => Tag::secondary().small().child("geosite").into_any_element(),
    }
}

fn kind_items() -> Vec<LabeledItem<RuleKind>> {
    [
        (RuleKind::Geosite, "Geosite"),
        (RuleKind::Domain, "Domain"),
        (RuleKind::Regex, "Regex"),
    ]
    .into_iter()
    .map(|(value, label)| LabeledItem {
        value,
        label: label.into(),
    })
    .collect()
}

fn geosite_items(index: &GeositeIndex, extra: Option<String>) -> Vec<LabeledItem<String>> {
    let GeositeIndex::Ready(names) = index else {
        return Vec::new();
    };
    let mut items: Vec<LabeledItem<String>> = names
        .iter()
        .map(|name| LabeledItem {
            value: name.clone(),
            label: name.clone().into(),
        })
        .collect();
    if let Some(extra) = extra.filter(|name| !geosite::is_known(names, name)) {
        items.push(LabeledItem {
            value: extra.clone(),
            label: extra.into(),
        });
    }
    items.sort_by(|a, b| a.value.cmp(&b.value));
    items
}

fn geosite_selection(
    index: &GeositeIndex,
    extra: Option<String>,
) -> (Vec<LabeledItem<String>>, Option<String>) {
    let items = geosite_items(index, extra.clone());
    let selected = extra.filter(|name| items.iter().any(|item| item.value == *name));
    (items, selected)
}

fn rule_placeholder(kind: RuleKind) -> &'static str {
    match kind {
        RuleKind::Domain => "example.com",
        RuleKind::Regex => r"^ads\.",
        RuleKind::Geosite => "geosite list name, e.g. netflix",
    }
}

struct RuleDraft {
    state: Entity<AppState>,
    input: Entity<InputState>,
    kind: RuleKind,
    kind_select: Entity<SelectState<Vec<LabeledItem<RuleKind>>>>,
    _kind_subscription: Subscription,
    geosite_index: GeositeIndex,
    geosite_select: Entity<SelectState<SearchableVec<LabeledItem<String>>>>,
    _geosite_subscription: Subscription,
    _index_subscription: Subscription,
    error: Option<SharedString>,
    editing: Option<String>,
}

impl RuleDraft {
    fn new(
        state: Entity<AppState>,
        editing: Option<&DomainRule>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let geosite_index = state.read(cx).geosite_index.clone();
        let kinds = kind_items();
        let (value, kind, id) = match editing {
            Some(rule) => (rule.value.clone(), rule.kind, Some(rule.id.clone())),
            None => (String::new(), kinds[0].value, None),
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(value.clone())
                .placeholder(rule_placeholder(kind))
        });
        let (kind_select, kind_subscription) =
            select(cx, window, kinds, Some(&kind), |draft, kind, window, cx| {
                if draft.kind == kind {
                    return;
                }
                let clear_input = draft.kind == RuleKind::Geosite || kind == RuleKind::Geosite;
                draft.kind = kind;
                draft.error = None;
                draft.input.update(cx, |input, cx| {
                    input.set_placeholder(rule_placeholder(kind), window, cx);
                    if clear_input {
                        input.set_value("", window, cx);
                    }
                });
                if kind == RuleKind::Geosite {
                    draft.sync_geosite_items(window, cx);
                }
                cx.notify();
            });

        let (items, geosite) = if kind == RuleKind::Geosite {
            geosite_selection(&geosite_index, geosite::normalize_tag(&value))
        } else {
            (Vec::new(), None)
        };
        let (geosite_select, geosite_subscription) =
            searchable_select(cx, window, items, geosite.as_ref(), |draft, _, _, cx| {
                draft.error = None;
                cx.notify();
            });

        let index_subscription = cx.observe_in(&state, window, |draft, state, window, cx| {
            let geosite_index = state.read(cx).geosite_index.clone();
            if draft.geosite_index != geosite_index {
                draft.geosite_index = geosite_index;
                if draft.kind == RuleKind::Geosite {
                    draft.sync_geosite_items(window, cx);
                }
                cx.notify();
            }
        });

        Self {
            state,
            input,
            kind,
            kind_select,
            _kind_subscription: kind_subscription,
            geosite_index,
            geosite_select,
            _geosite_subscription: geosite_subscription,
            _index_subscription: index_subscription,
            error: None,
            editing: id,
        }
    }

    fn sync_geosite_items(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .geosite_select
            .read(cx)
            .selected_value()
            .cloned()
            .or_else(|| geosite::normalize_tag(self.input.read(cx).value().as_str()));
        let (items, selected) = geosite_selection(&self.geosite_index, current);
        self.geosite_select.update(cx, |select, cx| {
            select.set_items(items.into(), window, cx);
            match &selected {
                Some(name) => select.set_selected_value(name, window, cx),
                None => select.set_selected_index(None, window, cx),
            }
        });
    }
}

impl Render for RuleDraft {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;
        let error = self.error.clone();
        let geosite_ready = matches!(&self.geosite_index, GeositeIndex::Ready(_));
        let unavailable = matches!(&self.geosite_index, GeositeIndex::Unavailable);

        v_flex()
            .w_full()
            .gap_3()
            .child(Select::new(&self.kind_select).w_full())
            .when(self.kind == RuleKind::Geosite, |this| {
                if geosite_ready {
                    this.child(
                        Select::new(&self.geosite_select)
                            .w_full()
                            .placeholder("Select a geosite list")
                            .search_placeholder("Search geosite lists…"),
                    )
                } else {
                    this.child(Input::new(&self.input).cleanable(true)).child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .when(!unavailable, |row| row.child(Spinner::new().small()))
                            .child(
                                div().text_xs().text_color(muted).child(if unavailable {
                                    "Couldn't load the geosite index. Enter a geosite list name, e.g. netflix."
                                } else {
                                    "Loading the geosite index…"
                                }),
                            )
                            .when(unavailable, |row| {
                                row.child(
                                    Button::new("retry-geosite-index")
                                        .ghost()
                                        .small()
                                        .label("Retry")
                                        .on_click({
                                            let state = self.state.clone();
                                            move |_, _, cx| {
                                                state.update(cx, |state, cx| {
                                                    state.refresh_geosite_index(cx)
                                                });
                                            }
                                        }),
                                )
                            }),
                    )
                }
            })
            .when(self.kind != RuleKind::Geosite, |this| {
                this.child(Input::new(&self.input).cleanable(true))
            })
            .when_some(error, |this, error| {
                this.child(div().text_xs().text_color(danger).child(error))
            })
    }
}

struct RuleFooterButton {
    draft: Entity<RuleDraft>,
    _subscription: Subscription,
}

impl RuleFooterButton {
    fn new(draft: Entity<RuleDraft>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&draft, |_, _, cx| cx.notify());
        Self {
            draft,
            _subscription: subscription,
        }
    }
}

impl Render for RuleFooterButton {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut button = div();
        let (kind, geosite) = {
            let draft = self.draft.read(cx);
            (
                draft.kind,
                draft.geosite_select.read(cx).selected_value().cloned(),
            )
        };
        if kind == RuleKind::Geosite
            && let Some(tag) = geosite
        {
            button = button.child(
                Button::new("view-geosite-list")
                    .ghost()
                    .label("View list")
                    .on_click(move |_, window, cx| open_geosite_list(tag.clone(), window, cx)),
            );
        }
        button
    }
}

fn rule_validation_error(input: &str, kind: RuleKind) -> Option<SharedString> {
    match kind {
        RuleKind::Domain => domains::normalize_domain(input)
            .is_none()
            .then(|| "Enter a valid domain like example.com".into()),
        RuleKind::Regex => domains::regex_error(input.trim()).map(SharedString::from),
        RuleKind::Geosite => geosite::normalize_tag(input)
            .is_none()
            .then(|| "Geosite list names use lowercase letters, digits, and . _ @ ! -".into()),
    }
}

fn open_rule_dialog(
    state: Entity<AppState>,
    editing: Option<DomainRule>,
    window: &mut Window,
    cx: &mut App,
) {
    let is_editing = editing.is_some();
    let action = if is_editing { "Save" } else { "Add" };
    let draft = cx.new(|cx| RuleDraft::new(state.clone(), editing.as_ref(), window, cx));
    let footer_button = cx.new(|cx| RuleFooterButton::new(draft.clone(), cx));
    let focused = std::cell::Cell::new(false);

    window.open_alert_dialog(cx, {
        let draft = draft.clone();
        let state = state.clone();
        let footer_button = footer_button.clone();
        move |alert, window, cx| {
            if !focused.replace(true) {
                let (kind, ready) = {
                    let draft = draft.read(cx);
                    (
                        draft.kind,
                        matches!(&draft.geosite_index, GeositeIndex::Ready(_)),
                    )
                };
                let handle = if kind == RuleKind::Geosite && ready {
                    let draft = draft.read(cx);
                    draft.geosite_select.read(cx).focus_handle(cx)
                } else {
                    draft.read(cx).input.focus_handle(cx)
                };
                handle.focus(window, cx);
            }

            alert
                .title(if is_editing { "Edit rule" } else { "Add rule" })
                .footer(
                    DialogFooter::new()
                        .w_full()
                        .justify_between()
                        .child(footer_button.clone())
                        .child(
                            h_flex()
                                .gap_2()
                                .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                                .child(
                                    DialogAction::new()
                                        .child(Button::new("ok").primary().label(action)),
                                ),
                        ),
                )
                .child(draft.clone())
                .on_ok({
                    let draft = draft.clone();
                    let state = state.clone();
                    move |event, window, cx| submit_rule(&draft, &state, event, window, cx)
                })
        }
    });
}

fn submit_rule(
    draft: &Entity<RuleDraft>,
    state: &Entity<AppState>,
    _: &ClickEvent,
    _: &mut Window,
    cx: &mut App,
) -> bool {
    let (text, kind, editing, geosite) = {
        let draft = draft.read(cx);
        (
            draft.input.read(cx).value().to_string(),
            draft.kind,
            draft.editing.clone(),
            draft.geosite_select.read(cx).selected_value().cloned(),
        )
    };
    let index = state.read(cx).geosite_index.clone();
    let value = match (kind, &index) {
        (RuleKind::Geosite, GeositeIndex::Ready(_)) => geosite.unwrap_or_default(),
        _ => text,
    };
    let error = if kind == RuleKind::Geosite {
        match &index {
            GeositeIndex::Ready(_) if value.is_empty() => {
                Some(SharedString::from("Select a geosite list"))
            }
            GeositeIndex::Ready(names) if !geosite::is_known(names, &value) => Some(
                SharedString::from(format!("{value} isn't a sing-geosite list")),
            ),
            GeositeIndex::Ready(_) => None,
            _ => rule_validation_error(&value, kind),
        }
    } else {
        rule_validation_error(&value, kind)
    };
    if let Some(message) = error {
        draft.update(cx, |draft, cx| {
            draft.error = Some(message);
            cx.notify();
        });
        return false;
    }
    match editing {
        Some(id) => state.update(cx, |state, cx| state.update_rule(&id, &value, kind, cx)),
        None => state.update(cx, |state, cx| state.add_rule(&value, kind, cx)),
    }
    true
}

fn confirm_delete(state: Entity<AppState>, rule: DomainRule, window: &mut Window, cx: &mut App) {
    window.open_alert_dialog(cx, {
        let label = rule.value.clone();
        move |alert, _, cx| {
            alert
                .confirm()
                .icon(
                    Icon::new(IconName::TriangleAlert)
                        .large()
                        .text_color(cx.theme().danger),
                )
                .title("Delete rule?")
                .description(format!(
                    "“{label}” will no longer be routed through the tunnel."
                ))
                .ok_text("Delete")
                .ok_variant(ButtonVariant::Danger)
                .on_ok({
                    let state = state.clone();
                    let id = rule.id.clone();
                    move |_, _, cx| {
                        state.update(cx, |state, cx| state.remove_rule(&id, cx));
                        true
                    }
                })
        }
    });
}
