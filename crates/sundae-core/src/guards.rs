use std::fmt;

use crate::NavTarget;

/// Maximum number of redirect hops allowed for one navigation.
pub const MAX_GUARD_REDIRECTS: usize = 8;

/// The result of evaluating a guard.
///
/// Rendering a denial state in place is layout or page state, not a guard
/// outcome. A redirect is a history replacement; exceeding the redirect limit
/// is diagnosed in development and resolves to not-found in release builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guard<R> {
    /// The location may be entered.
    Allow,
    /// Replace the destination with another typed route, preserving the current
    /// query string and fragment, and evaluate again.
    Redirect(R),
    /// Replace the destination with an explicit target (route, query string,
    /// and fragment) and evaluate again.
    ///
    /// A guard can use this to carry a return location, for example
    /// `NavTarget::new(Route::LoginPage).with_param("next", &info.location())`.
    RedirectTo(NavTarget<R>),
    /// Resolve the navigation to the app's not-found state.
    NotFound,
}

impl<R> Guard<R> {
    /// Map the redirect route while preserving the outcome.
    pub fn map<O>(self, f: impl FnOnce(R) -> O) -> Guard<O> {
        match self {
            Self::Allow => Guard::Allow,
            Self::Redirect(route) => Guard::Redirect(f(route)),
            Self::RedirectTo(target) => Guard::RedirectTo(target.map(f)),
            Self::NotFound => Guard::NotFound,
        }
    }
}

/// The final outcome of a navigation after resolving guard redirects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardResolution<R> {
    /// Every guard allowed the final target (route, query string, and fragment).
    Allowed(NavTarget<R>),
    /// A guard denied the navigation with no redirect target.
    NotFound,
}

/// Guard redirects exceeded [`MAX_GUARD_REDIRECTS`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedirectLoop<R> {
    limit: usize,
    chain: Vec<R>,
}

impl<R> RedirectLoop<R> {
    /// The redirect limit that was exceeded.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The route chain visited, starting with the original destination and
    /// including every redirect target attempted.
    pub fn chain(&self) -> &[R] {
        &self.chain
    }
}

impl<R: fmt::Debug> fmt::Display for RedirectLoop<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "guard redirects exceeded {} hops: {:?}",
            self.limit, self.chain
        )
    }
}

impl<R: fmt::Debug> std::error::Error for RedirectLoop<R> {}

fn with_preserved_parts<R>(route: R, query: Option<&str>, fragment: Option<&str>) -> NavTarget<R> {
    let mut target = NavTarget::new(route);
    if let Some(query) = query {
        target = target.with_query(query);
    }
    if let Some(fragment) = fragment {
        target = target.with_fragment(fragment);
    }
    target
}

/// Evaluate guards and follow redirects up to [`MAX_GUARD_REDIRECTS`] hops.
///
/// `initial` is the entered target (route, query string, and fragment).
/// `evaluate` runs all applicable guards for the candidate route with the
/// current query string and fragment and combines their outcomes into one
/// [`Guard`]. [`Guard::Redirect`] replaces the route while preserving the
/// current query string and fragment; [`Guard::RedirectTo`] replaces the whole
/// target. Redirects are followed by evaluating the new target from scratch.
/// A guard redirect is a history replacement, so the caller commits history
/// only for the final allowed target.
///
/// A chain of eight redirects followed by `Allow` is accepted. A ninth
/// redirect returns [`RedirectLoop`] whose chain contains the initial route
/// and every attempted redirect target for development diagnostics.
pub fn resolve_guards<R: Clone>(
    initial: NavTarget<R>,
    mut evaluate: impl FnMut(&R, &str, Option<&str>) -> Guard<R>,
) -> Result<GuardResolution<R>, RedirectLoop<R>> {
    let mut current = initial;
    let mut chain = vec![current.route().clone()];
    let mut redirects = 0;

    loop {
        let outcome = {
            let query = current.query_string().unwrap_or("");
            evaluate(current.route(), query, current.fragment())
        };
        match outcome {
            Guard::Allow => return Ok(GuardResolution::Allowed(current)),
            Guard::NotFound => return Ok(GuardResolution::NotFound),
            Guard::Redirect(next) => {
                let target = with_preserved_parts(next, current.query_string(), current.fragment());
                redirects += 1;
                chain.push(target.route().clone());
                if redirects > MAX_GUARD_REDIRECTS {
                    return Err(RedirectLoop {
                        limit: MAX_GUARD_REDIRECTS,
                        chain,
                    });
                }
                current = target;
            }
            Guard::RedirectTo(target) => {
                redirects += 1;
                chain.push(target.route().clone());
                if redirects > MAX_GUARD_REDIRECTS {
                    return Err(RedirectLoop {
                        limit: MAX_GUARD_REDIRECTS,
                        chain,
                    });
                }
                current = target;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target<R>(route: R) -> NavTarget<R> {
        NavTarget::new(route)
    }

    #[test]
    fn allows_and_denies() {
        let allowed = resolve_guards(target(1), |_, _, _| Guard::Allow).unwrap();
        assert_eq!(allowed, GuardResolution::Allowed(target(1)));

        let denied = resolve_guards(target(1), |_, _, _| Guard::NotFound).unwrap();
        assert_eq!(denied, GuardResolution::NotFound);
    }

    #[test]
    fn redirects_are_followed() {
        let resolved = resolve_guards(target(0), |value, _, _| {
            if *value < 3 {
                Guard::Redirect(value + 1)
            } else {
                Guard::Allow
            }
        })
        .unwrap();
        assert_eq!(resolved, GuardResolution::Allowed(target(3)));
    }

    #[test]
    fn redirect_preserves_query_and_fragment_while_redirect_to_replaces_them() {
        let start = target(0).with_query("from=deep").with_fragment("top");
        let resolved = resolve_guards(start, |route, query, fragment| match *route {
            0 => Guard::Redirect(1),
            1 => {
                assert_eq!(query, "from=deep");
                assert_eq!(fragment, Some("top"));
                Guard::RedirectTo(target(2).with_param("next", "/compose"))
            }
            2 => {
                assert_eq!(query, "next=%2Fcompose");
                assert_eq!(fragment, None);
                Guard::Allow
            }
            _ => unreachable!(),
        })
        .unwrap();
        assert_eq!(
            resolved,
            GuardResolution::Allowed(target(2).with_param("next", "/compose"))
        );
    }

    #[test]
    fn eight_redirects_are_allowed_and_nine_loop() {
        let mut visited = Vec::new();
        let resolved = resolve_guards(target(0), |value, _, _| {
            visited.push(*value);
            if *value < 8 {
                Guard::Redirect(value + 1)
            } else {
                Guard::Allow
            }
        })
        .unwrap();
        assert_eq!(resolved, GuardResolution::Allowed(target(8)));
        assert_eq!(visited, [0, 1, 2, 3, 4, 5, 6, 7, 8]);

        let error =
            resolve_guards(target(0), |value, _, _| Guard::Redirect(value + 1)).unwrap_err();
        assert_eq!(error.limit(), MAX_GUARD_REDIRECTS);
        assert_eq!(error.chain(), &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(error.to_string().contains("8"));
        assert!(error.to_string().contains("[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]"));
    }
}
