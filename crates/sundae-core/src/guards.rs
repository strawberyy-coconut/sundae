use std::fmt;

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
    /// Replace the destination with another typed route and evaluate again.
    Redirect(R),
    /// Resolve the navigation to the app's not-found state.
    NotFound,
}

impl<R> Guard<R> {
    /// Map the redirect route while preserving the outcome.
    pub fn map<O>(self, f: impl FnOnce(R) -> O) -> Guard<O> {
        match self {
            Self::Allow => Guard::Allow,
            Self::Redirect(route) => Guard::Redirect(f(route)),
            Self::NotFound => Guard::NotFound,
        }
    }
}

/// The final outcome of a navigation after resolving guard redirects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuardResolution<R> {
    /// Every guard allowed the final route.
    Allowed(R),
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

/// Evaluate guards and follow redirects up to [`MAX_GUARD_REDIRECTS`] hops.
///
/// `evaluate` runs all applicable guards for the candidate route and combines
/// their outcomes into one [`Guard`]. Redirects are followed by evaluating the
/// new route from scratch. A guard redirect is a replacement, so the caller
/// commits history only for the final allowed route.
///
/// A chain of eight redirects followed by `Allow` is accepted. A ninth
/// redirect returns [`RedirectLoop`] whose chain contains the initial route
/// and every attempted redirect target for development diagnostics.
pub fn resolve_guards<R: Clone>(
    initial: R,
    mut evaluate: impl FnMut(&R) -> Guard<R>,
) -> Result<GuardResolution<R>, RedirectLoop<R>> {
    let mut current = initial;
    let mut chain = vec![current.clone()];
    let mut redirects = 0;

    loop {
        match evaluate(&current) {
            Guard::Allow => return Ok(GuardResolution::Allowed(current)),
            Guard::NotFound => return Ok(GuardResolution::NotFound),
            Guard::Redirect(next) => {
                redirects += 1;
                chain.push(next.clone());
                if redirects > MAX_GUARD_REDIRECTS {
                    return Err(RedirectLoop {
                        limit: MAX_GUARD_REDIRECTS,
                        chain,
                    });
                }
                current = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_and_denies() {
        let allowed = resolve_guards(1, |_| Guard::Allow).unwrap();
        assert_eq!(allowed, GuardResolution::Allowed(1));

        let denied = resolve_guards(1, |_| Guard::NotFound).unwrap();
        assert_eq!(denied, GuardResolution::NotFound);
    }

    #[test]
    fn redirects_are_followed() {
        let resolved = resolve_guards(0, |value| {
            if *value < 3 {
                Guard::Redirect(value + 1)
            } else {
                Guard::Allow
            }
        })
        .unwrap();
        assert_eq!(resolved, GuardResolution::Allowed(3));
    }

    #[test]
    fn eight_redirects_are_allowed_and_nine_loop() {
        let mut visited = Vec::new();
        let resolved = resolve_guards(0, |value| {
            visited.push(*value);
            if *value < 8 {
                Guard::Redirect(value + 1)
            } else {
                Guard::Allow
            }
        })
        .unwrap();
        assert_eq!(resolved, GuardResolution::Allowed(8));
        assert_eq!(visited, [0, 1, 2, 3, 4, 5, 6, 7, 8]);

        let error = resolve_guards(0, |value| Guard::Redirect(value + 1)).unwrap_err();
        assert_eq!(error.limit(), MAX_GUARD_REDIRECTS);
        assert_eq!(error.chain(), &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(error.to_string().contains("8"));
        assert!(error.to_string().contains("[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]"));
    }
}
