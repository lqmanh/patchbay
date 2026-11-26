use std::sync::{Arc, LazyLock};

use gpui_kit::component::{
    ActiveTheme, Icon, IconName, IndexPath, StyledExt as _,
    empty::{
        Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant,
        EmptyTitle,
    },
    h_flex,
    scroll::ScrollableElement as _,
    select::{SearchableVec, SelectDelegate, SelectEvent, SelectItem, SelectState},
    separator::Separator,
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;

/// Shared widths so field controls line up across pages.
pub const CONTROL_WIDTH: Pixels = px(160.);
pub const MENU_WIDTH: Pixels = px(240.);

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../../assets/icon/patchbay-mark.svg").to_vec(),
    ))
});

/// The full-color app logo; size it with `size_*`.
pub fn logo() -> Img {
    img(LOGO.clone())
}

pub fn field_row(
    cx: &App,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement + 'static,
) -> impl IntoElement + 'static {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .w_full()
        .items_center()
        .gap_6()
        .px_4()
        .py_3()
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(div().text_sm().font_medium().child(title.into()))
                .child(div().text_xs().text_color(muted).child(description.into())),
        )
        .child(div().flex_shrink_0().child(control))
}

pub fn group_box(
    cx: &App,
    children: impl IntoIterator<Item = AnyElement>,
) -> impl IntoElement + 'static {
    v_flex()
        .w_full()
        .rounded(cx.theme().radius_lg)
        .border_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
        .children(children)
}

pub fn group_title(cx: &App, title: impl Into<SharedString>) -> impl IntoElement + 'static {
    let muted = cx.theme().muted_foreground;
    div()
        .px_1()
        .pb_2()
        .text_xs()
        .font_medium()
        .text_color(muted)
        .child(title.into())
}

pub fn separated_rows(cx: &App, rows: impl IntoIterator<Item = AnyElement>) -> Vec<AnyElement> {
    let border = cx.theme().border;
    let mut out = Vec::new();
    for (ix, row) in rows.into_iter().enumerate() {
        if ix > 0 {
            out.push(Separator::horizontal().color(border).into_any_element());
        }
        out.push(row);
    }
    out
}

pub fn page_body(id: &'static str, children: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div()
        .id(id)
        .size_full()
        .overflow_y_scroll()
        .child(v_flex().gap_6().p_6().children(children))
        .into_any_element()
}

pub fn scroll_list(
    id: &'static str,
    handle: &ScrollHandle,
    rows: impl IntoIterator<Item = AnyElement>,
) -> AnyElement {
    v_flex()
        .id(id)
        .relative()
        .size_full()
        .overflow_y_scroll()
        .track_scroll(handle)
        .vertical_scrollbar(handle)
        .children(rows)
        .into_any_element()
}

pub fn empty_state(
    icon: IconName,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    action: Option<AnyElement>,
) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(icon)),
                        )
                        .title(EmptyTitle::new().child(title.into()))
                        .description(EmptyDescription::new().child(description.into())),
                )
                .when_some(action, |this, action| {
                    this.content(EmptyContent::new().child(action))
                }),
        )
        .into_any_element()
}

/// Creates a select for `items` starting at `selected`, and forwards each
/// confirmed pick to `on_confirm`.
pub(crate) fn select<T, S>(
    cx: &mut Context<S>,
    window: &mut Window,
    items: Vec<T>,
    selected: Option<&T::Value>,
    on_confirm: impl Fn(&mut S, T::Value, &mut Window, &mut Context<S>) + 'static,
) -> (Entity<SelectState<Vec<T>>>, Subscription)
where
    T: SelectItem + 'static,
    S: 'static,
{
    let index = selected_index(&items, selected);
    let select = cx.new(|cx| SelectState::new(items, index, window, cx));
    let subscription = confirm_subscription(cx, window, &select, on_confirm);
    (select, subscription)
}

/// Like [`select`], with a search field in the open menu.
pub(crate) fn searchable_select<T, S>(
    cx: &mut Context<S>,
    window: &mut Window,
    items: Vec<T>,
    selected: Option<&T::Value>,
    on_confirm: impl Fn(&mut S, T::Value, &mut Window, &mut Context<S>) + 'static,
) -> (Entity<SelectState<SearchableVec<T>>>, Subscription)
where
    T: SelectItem + 'static,
    S: 'static,
{
    let index = selected_index(&items, selected);
    let select = cx
        .new(|cx| SelectState::new(SearchableVec::new(items), index, window, cx).searchable(true));
    let subscription = confirm_subscription(cx, window, &select, on_confirm);
    (select, subscription)
}

fn selected_index<T: SelectItem>(items: &[T], selected: Option<&T::Value>) -> Option<IndexPath> {
    selected
        .and_then(|value| items.iter().position(|item| item.value() == value))
        .map(IndexPath::new)
}

fn confirm_subscription<D, S>(
    cx: &mut Context<S>,
    window: &mut Window,
    select: &Entity<SelectState<D>>,
    on_confirm: impl Fn(&mut S, <D::Item as SelectItem>::Value, &mut Window, &mut Context<S>) + 'static,
) -> Subscription
where
    D: SelectDelegate + 'static,
    <D::Item as SelectItem>::Value: PartialEq + Clone,
    S: 'static,
{
    cx.subscribe_in(
        select,
        window,
        move |this, _, event: &SelectEvent<D>, window, cx| {
            if let SelectEvent::Confirm(Some(value)) = event {
                on_confirm(this, value.clone(), window, cx);
            }
        },
    )
}
