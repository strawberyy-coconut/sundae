//! `/login` — sign-in page and guard return-to target.
//!
//! Validation focus: the guard redirects to `/login?next=<attempted
//! location>`. This page parses `next` back into a typed `NavTarget` with
//! `Route::parse_target`, signs in through the root state scope, and replaces
//! the login entry with the intended target in the same turn. The upstream
//! sign-in message drains before navigation resolves, so the guard allows the
//! target on the first attempt.

use sundae::widget::{button, column, container, row, text};
use sundae::{Query, Subscription, View};

use crate::routes::Cmd;

use crate::routes::Route;
use crate::routes::state;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct LoginQuery {
    pub next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SignIn,
    Cancel,
}

#[sundae::page]
impl Page {
    pub fn init() -> (Page, Cmd<Message>) {
        (Page::default(), Cmd::none())
    }

    pub fn update(page: &mut Page, message: Message, query: Query<LoginQuery>) -> Cmd<Message> {
        match message {
            Message::SignIn => {
                page.error = None;
                let next = query.as_ref().ok().and_then(|query| query.next.as_deref());
                let destination = match next {
                    Some(next) => match Route::parse_target(next) {
                        Ok(target) => Cmd::replace_to(target),
                        Err(_) => {
                            page.error = Some("That return link is not valid.".to_owned());
                            return Cmd::none();
                        }
                    },
                    None => Cmd::push(Route::ComposePage),
                };
                Cmd::batch([
                    Cmd::send(state::Message::SignIn {
                        name: "Ada".to_owned(),
                    }),
                    destination,
                ])
            }
            Message::Cancel => Cmd::push(Route::WallPage),
        }
    }

    pub fn subscriptions(_page: &Page) -> Subscription<Message> {
        Subscription::none()
    }

    pub fn view(page: &Page, session: state::View<'_>) -> View<Message> {
        let mut children: Vec<View<Message>> = vec![
            text("Sign in").size(22).into(),
            text(
                "The compose route is guarded. A fresh load of /compose is replaced with /login?next=…, so this page and its return target survive a browser reload.",
            )
            .into(),
        ];
        match session.user() {
            Some(user) => {
                children.push(text(format!("Currently signed in as {user}.")).into());
            }
            None => {
                children.push(
                    text("Sign in to continue to the page you requested, or to the compose page by default.")
                        .into(),
                );
            }
        }
        if let Some(error) = &page.error {
            children.push(text(error.clone()).into());
        }
        let sign_in: View<Message> = button(text("Sign in as Ada and continue"))
            .on_press(Message::SignIn)
            .into();
        let cancel: View<Message> = button(text("Back to wall"))
            .on_press(Message::Cancel)
            .into();
        children.push(row([sign_in, cancel]).spacing(8).into());
        container(column(children).spacing(8)).padding(16).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sundae::Nav;

    #[test]
    fn sign_in_returns_to_the_typed_next_target() {
        let mut page = Page::default();
        let query = Query(Ok(LoginQuery {
            next: Some("/compose?from=deep#top".to_owned()),
        }));
        let command = Page::update(&mut page, Message::SignIn, query);
        match command.navigation() {
            Some(Nav::ReplaceTo(target)) => {
                assert_eq!(target.route(), &Route::ComposePage);
                assert_eq!(target.query_string(), Some("from=deep"));
                assert_eq!(target.fragment(), Some("top"));
            }
            other => panic!("expected ReplaceTo target, got {other:?}"),
        }
        assert!(page.error.is_none());
    }

    #[test]
    fn invalid_next_shows_an_error_without_navigating() {
        let mut page = Page::default();
        let query = Query(Ok(LoginQuery {
            next: Some("/not-a-route".to_owned()),
        }));
        let command = Page::update(&mut page, Message::SignIn, query);
        assert!(command.navigation().is_none());
        assert!(page.error.is_some());
    }

    #[test]
    fn sign_in_without_next_pushes_compose() {
        let mut page = Page::default();
        let command = Page::update(&mut page, Message::SignIn, Query(Ok(LoginQuery::default())));
        assert!(matches!(
            command.navigation(),
            Some(Nav::Push(Route::ComposePage))
        ));
    }
}
