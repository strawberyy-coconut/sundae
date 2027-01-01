//! `/` — wall page.
//!
//! Validation focus: query/fragment display through `Query<T>` and
//! `RouteInfo`, in-app query changes through explicit `NavTarget` commands, a
//! shared root-owned fetch (started here but surviving page changes), and a
//! fetched image loaded from an app-owned static asset.

use sundae::widget::{button, column, container, image, row, text};
use sundae::{Length, NavTarget, Query, RouteInfo, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

/// Query parameters displayed on the wall.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct WallQuery {
    pub filter: String,
    pub sort: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Open(u64),
    Compose,
    ReloadSeed,
    FilterAll,
    FilterPinned,
    SortNewest,
    ClearFilters,
}

fn wall_target(filter: Option<&str>, sort: Option<&str>) -> NavTarget<Route> {
    let mut target = NavTarget::new(Route::WallPage);
    if let Some(filter) = filter {
        target = target.with_param("filter", filter);
    }
    if let Some(sort) = sort {
        target = target.with_param("sort", sort);
    }
    target
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        // Root-owned fetch: if the visitor navigates away before it finishes,
        // the result still lands in shared state.
        (Page, Cmd::send(state::Message::EnsureLoaded))
    }

    pub fn update(_page: &mut Page, message: Message, query: Query<WallQuery>) -> Cmd<Message> {
        let current = query.as_ref().ok().cloned().unwrap_or_default();
        let filter = (!current.filter.is_empty()).then_some(current.filter.as_str());
        let sort = (!current.sort.is_empty()).then_some(current.sort.as_str());

        match message {
            Message::Open(id) => Cmd::push(Route::DetailPage { id }),
            Message::Compose => Cmd::push(Route::ComposePage),
            Message::ReloadSeed => Cmd::send(state::Message::EnsureLoaded),
            // Explicit targets replace query/fragment; the wall page instance
            // stays mounted because query changes are not route identity.
            Message::FilterAll => Cmd::push_to(wall_target(None, sort)),
            Message::FilterPinned => Cmd::push_to(wall_target(Some("pinned"), sort)),
            Message::SortNewest => Cmd::push_to(wall_target(filter, Some("new"))),
            Message::ClearFilters => Cmd::push_to(NavTarget::new(Route::WallPage)),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(
        _page: &Page,
        query: Query<WallQuery>,
        info: RouteInfo<'_>,
        session: state::View<'_>,
    ) -> View<Message> {
        let mut children: Vec<View<Message>> = vec![
            text("Guestbook wall").size(22).into(),
            text("This is a web-only validation app: fetch, query/fragment, guard redirect, and browser history checks live here.").into(),
        ];

        let query_line = match query.as_ref() {
            Ok(query) => format!(
                "Query filter: {} · sort: {}",
                if query.filter.is_empty() {
                    "(none)"
                } else {
                    &query.filter
                },
                if query.sort.is_empty() {
                    "(none)"
                } else {
                    &query.sort
                },
            ),
            Err(error) => format!("Query parse error (ordinary page data): {error}"),
        };
        children.push(text(query_line).into());
        children.push(
            text(format!(
                "Location: {} · fragment: {}",
                info.path,
                info.fragment.unwrap_or("(none)")
            ))
            .into(),
        );

        let filter_all: View<Message> = button(text("Filter: all"))
            .on_press(Message::FilterAll)
            .into();
        let filter_pinned: View<Message> = button(text("Filter: pinned"))
            .on_press(Message::FilterPinned)
            .into();
        let sort_newest: View<Message> = button(text("Sort: newest"))
            .on_press(Message::SortNewest)
            .into();
        let clear: View<Message> = button(text("Clear query"))
            .on_press(Message::ClearFilters)
            .into();
        children.push(
            row([filter_all, filter_pinned, sort_newest, clear])
                .spacing(8)
                .into(),
        );
        children.push(
            text("These filter buttons use Cmd::push_to(NavTarget) with an explicit query string; pushing a new route preserves the current query and fragment.").into(),
        );

        match session.load() {
            state::LoadState::NotStarted => {
                children.push(text("Seed assets have not been requested yet.").into());
            }
            state::LoadState::Loading => {
                children.push(text("Fetching /assets/messages.json and /assets/stamp.png…").into());
            }
            state::LoadState::Failed(error) => {
                children.push(text(format!("Seed fetch failed: {error}")).into());
                children.push(
                    button(text("Retry fetch"))
                        .on_press(Message::ReloadSeed)
                        .into(),
                );
            }
            state::LoadState::Loaded => {
                if let Some(stamp) = session.stamp() {
                    let stamp_view: View<Message> = image(stamp.clone())
                        .width(Length::Fixed(144.0))
                        .height(Length::Fixed(96.0))
                        .into();
                    children.push(text("Stamp image decoded from fetched bytes:").into());
                    children.push(stamp_view);
                }
            }
        }

        if session.entries().is_empty() {
            if matches!(session.load(), state::LoadState::Loaded) {
                children.push(text("No entries yet.").into());
            }
        } else {
            for entry in session.entries() {
                let origin = if entry.local { "local" } else { "fetched" };
                let line: View<Message> = text(format!(
                    "#{} [{}] {}: {}",
                    entry.id, origin, entry.author, entry.text
                ))
                .into();
                let open: View<Message> = button(text("Open"))
                    .on_press(Message::Open(entry.id))
                    .into();
                children.push(row([line, open]).spacing(8).into());
            }
        }

        let compose: View<Message> = button(text("Write a message (guarded)"))
            .on_press(Message::Compose)
            .into();
        children.push(compose);

        container(column(children).spacing(8)).padding(16).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sundae::Nav;

    #[test]
    fn filter_buttons_emit_explicit_nav_targets_and_keep_the_other_parameter() {
        let mut page = Page;
        let query = Query(Ok(WallQuery {
            filter: String::new(),
            sort: "new".to_owned(),
        }));

        let command = Page::update(&mut page, Message::FilterPinned, query);
        match command.navigation() {
            Some(Nav::PushTo(target)) => {
                assert_eq!(target.route(), &Route::WallPage);
                assert_eq!(target.query_string(), Some("filter=pinned&sort=new"));
                assert_eq!(target.fragment(), None);
            }
            other => panic!("expected PushTo target, got {other:?}"),
        }

        let query = Query(Ok(WallQuery {
            filter: "pinned".to_owned(),
            sort: String::new(),
        }));
        let command = Page::update(&mut page, Message::SortNewest, query);
        match command.navigation() {
            Some(Nav::PushTo(target)) => {
                assert_eq!(target.query_string(), Some("filter=pinned&sort=new"));
            }
            other => panic!("expected PushTo target, got {other:?}"),
        }

        let command = Page::update(
            &mut page,
            Message::ClearFilters,
            Query(Ok(WallQuery::default())),
        );
        match command.navigation() {
            Some(Nav::PushTo(target)) => {
                assert_eq!(target.route(), &Route::WallPage);
                assert_eq!(target.query_string(), None);
            }
            other => panic!("expected PushTo target, got {other:?}"),
        }
    }
}
