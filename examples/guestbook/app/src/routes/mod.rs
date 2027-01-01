//! Guestbook's complete route table.

pub mod layouts;
pub mod pages;
pub mod state;

use layouts::shell;
use pages::{about, compose, detail, login, wall};
use sundae::{Guard, NavTarget, RouteInfo};

/// Redirect signed-out visitors from guarded routes to the login page.
///
/// The redirect target carries the attempted location in a `next` query
/// parameter, so returning after sign-in is typed, preserves the attempted
/// query and fragment, and survives a browser reload of the login URL.
pub fn require_signed_in(session: state::View<'_>, info: RouteInfo<'_>) -> Guard<Route> {
    if session.signed_in() {
        Guard::Allow
    } else {
        Guard::RedirectTo(NavTarget::new(Route::LoginPage).with_param("next", &info.location()))
    }
}

sundae::routes! {
    root state {
        layout shell::Shell {
            "/" => wall::Page,
            "/messages/{id}" (id: u64) => detail::Page,
            "/login" => login::Page,
            "/compose" [guard = require_signed_in] => compose::Page,
            "/about" => about::Page,
        }
    }
}
