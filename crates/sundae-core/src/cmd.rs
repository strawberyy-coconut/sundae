use std::fmt;

use iced_futures::MaybeSend;
use iced_runtime::Task;

use crate::LayoutOwner;

/// An upstream message addressed to an owner above its emitter.
///
/// Generated upstream enums implement this trait. Upstream messages only
/// travel to strict ancestors in the static route tree, so draining them
/// always terminates. The name is carried for diagnostics such as conflicting
/// navigation intents.
pub trait UpstreamTarget {
    /// Human-readable owner name for diagnostics.
    fn target_name(&self) -> &'static str;
}

/// Convert a layout's own message into an app upstream message addressed to
/// that layout.
///
/// Generated upstream enums implement this per mounted layout. It is separate
/// from `From` so the layout message type can be named through the layout
/// contract without colliding with the reflexive `From<T> for T` impl.
pub trait UpstreamFromLayout<L: LayoutOwner>: Sized {
    /// Wrap a message for layout `L` as an upstream message.
    fn from_layout(message: L::Message) -> Self;
}

impl<L, U> UpstreamFromLayout<L> for U
where
    L: LayoutOwner,
    U: From<L::Message>,
{
    fn from_layout(message: L::Message) -> Self {
        Self::from(message)
    }
}

/// Encode one query component using the `application/x-www-form-urlencoded` rules
/// that [`serde_urlencoded`] uses when parsing `Query<T>`.
fn encode_query_component(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            other => {
                encoded.push('%');
                encoded.push(HEX[(other >> 4) as usize] as char);
                encoded.push(HEX[(other & 0x0f) as usize] as char);
            }
        }
    }
    encoded
}

/// A typed navigation target: a route plus an explicit query string and fragment.
///
/// [`Cmd::push`] and [`Cmd::replace`] keep the current location's query and
/// fragment. [`Cmd::push_to`] and [`Cmd::replace_to`] take a `NavTarget`
/// instead: the target's query and fragment **replace** the current ones, so
/// an absent query or fragment clears it.
///
/// ```
/// use sundae_core::{Cmd, NavTarget};
///
/// #[derive(Clone, PartialEq, Debug)]
/// enum Route {
///     Wall,
/// }
///
/// let target = NavTarget::new(Route::Wall)
///     .with_param("filter", "pinned")
///     .with_fragment("list");
/// assert_eq!(target.query_string(), Some("filter=pinned"));
/// let command: Cmd<(), (), Route> = Cmd::push_to(target);
/// assert!(command.navigation().is_some());
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavTarget<R> {
    route: R,
    query: Option<String>,
    fragment: Option<String>,
}

impl<R> NavTarget<R> {
    /// Create a target for `route` with no query string and no fragment.
    pub fn new(route: R) -> Self {
        Self {
            route,
            query: None,
            fragment: None,
        }
    }

    /// The typed route being navigated to.
    pub fn route(&self) -> &R {
        &self.route
    }

    /// The raw query string without the leading `?`, if any.
    pub fn query_string(&self) -> Option<&str> {
        self.query.as_deref()
    }

    /// The raw fragment without the leading `#`, if any.
    pub fn fragment(&self) -> Option<&str> {
        self.fragment.as_deref()
    }

    /// Replace the query string with a raw, already-encoded query.
    ///
    /// A leading `?` is stripped; an empty string clears the query.
    pub fn with_query(mut self, raw: impl Into<String>) -> Self {
        let raw = raw.into();
        let raw = raw.strip_prefix('?').unwrap_or(&raw);
        self.query = if raw.is_empty() {
            None
        } else {
            Some(raw.to_owned())
        };
        self
    }

    /// Append one percent-encoded `name=value` pair to the query string.
    ///
    /// Existing raw query parameters are preserved, separated by `&`.
    pub fn with_param(mut self, name: &str, value: &str) -> Self {
        let pair = format!(
            "{}={}",
            encode_query_component(name),
            encode_query_component(value)
        );
        self.query = Some(match self.query.take() {
            Some(existing) if !existing.is_empty() => format!("{existing}&{pair}"),
            _ => pair,
        });
        self
    }

    /// Replace the fragment with a raw fragment.
    ///
    /// A leading `#` is stripped; an empty string clears the fragment.
    pub fn with_fragment(mut self, fragment: impl Into<String>) -> Self {
        let fragment = fragment.into();
        let fragment = fragment.strip_prefix('#').unwrap_or(&fragment);
        self.fragment = if fragment.is_empty() {
            None
        } else {
            Some(fragment.to_owned())
        };
        self
    }

    /// Map the route value while preserving the query string and fragment.
    pub fn map<O>(self, f: impl FnOnce(R) -> O) -> NavTarget<O> {
        NavTarget {
            route: f(self.route),
            query: self.query,
            fragment: self.fragment,
        }
    }
}

/// A navigation intent carried by a command.
///
/// Routes are generated values; `Back` and `Forward` ask the history implementation to
/// move and wait for the resulting history event.
///
/// `Push` and `Replace` preserve the current query string and fragment.
/// `PushTo` and `ReplaceTo` carry an explicit [`NavTarget`] whose query and
/// fragment replace the current ones.
#[derive(Clone, Debug, PartialEq)]
pub enum Nav<R> {
    /// Push a new history entry for the route, preserving query and fragment.
    Push(R),
    /// Replace the current history entry with the route, preserving query and fragment.
    Replace(R),
    /// Push a new history entry for an explicit target.
    PushTo(NavTarget<R>),
    /// Replace the current history entry with an explicit target.
    ReplaceTo(NavTarget<R>),
    /// Move back one history entry.
    Back,
    /// Move forward one history entry.
    Forward,
}

impl<R: PartialEq> Nav<R> {
    /// Whether two intents are the same request and can be coalesced.
    ///
    /// `Push(a)` and `Replace(a)` disagree even when they name the same route.
    /// Target intents compare route, query string, and fragment.
    pub fn same_intent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Push(first), Self::Push(second))
            | (Self::Replace(first), Self::Replace(second)) => first == second,
            (Self::PushTo(first), Self::PushTo(second))
            | (Self::ReplaceTo(first), Self::ReplaceTo(second)) => first == second,
            (Self::Back, Self::Back) | (Self::Forward, Self::Forward) => true,
            _ => false,
        }
    }
}

impl<R> Nav<R> {
    fn kind(&self) -> &'static str {
        match self {
            Self::Push(_) => "Push",
            Self::Replace(_) => "Replace",
            Self::PushTo(_) => "PushTo",
            Self::ReplaceTo(_) => "ReplaceTo",
            Self::Back => "Back",
            Self::Forward => "Forward",
        }
    }

    /// Map the route value while preserving the intent kind.
    pub fn map<O>(self, f: impl FnOnce(R) -> O) -> Nav<O> {
        match self {
            Self::Push(route) => Nav::Push(f(route)),
            Self::Replace(route) => Nav::Replace(f(route)),
            Self::PushTo(target) => Nav::PushTo(target.map(f)),
            Self::ReplaceTo(target) => Nav::ReplaceTo(target.map(f)),
            Self::Back => Nav::Back,
            Self::Forward => Nav::Forward,
        }
    }
}

/// Two distinct navigation intents that were combined or collected together.
#[derive(Clone, Debug, PartialEq)]
pub struct NavConflict<R> {
    first: Nav<R>,
    second: Nav<R>,
}

impl<R> NavConflict<R> {
    /// The first intent in resolution order.
    pub fn first(&self) -> &Nav<R> {
        &self.first
    }

    /// The disagreeing intent that appeared later.
    pub fn second(&self) -> &Nav<R> {
        &self.second
    }

    /// Consume the conflict and return the two intents.
    pub fn into_parts(self) -> (Nav<R>, Nav<R>) {
        (self.first, self.second)
    }
}

impl<R: fmt::Debug> fmt::Display for NavConflict<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "conflicting navigation intents: {:?} followed by {:?}",
            self.first, self.second
        )
    }
}

impl<R: fmt::Debug> std::error::Error for NavConflict<R> {}

/// How conflicting navigation intents are handled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPolicy {
    /// Panic with the conflicting owners named.
    Panic,
    /// Keep the first intent in resolution order and ignore later ones.
    KeepFirst,
}

impl ConflictPolicy {
    /// The policy for the current build: panic in debug, keep first in release.
    pub const fn for_build() -> Self {
        if cfg!(debug_assertions) {
            Self::Panic
        } else {
            Self::KeepFirst
        }
    }
}

/// Collects the single navigation intent produced during one synchronous turn.
///
/// Identical intents (same kind and route) are coalesced. A distinct second
/// intent is a programming error: debug builds panic with both emitting owners
/// named, while release builds keep the first intent in resolution order.
#[derive(Debug)]
pub struct NavAccumulator<R> {
    policy: ConflictPolicy,
    intent: Option<(Nav<R>, String)>,
}

impl<R: PartialEq> Default for NavAccumulator<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: PartialEq> NavAccumulator<R> {
    /// Create an accumulator using [`ConflictPolicy::for_build`].
    pub fn new() -> Self {
        Self::with_policy(ConflictPolicy::for_build())
    }

    /// Create an accumulator with an explicit conflict policy.
    pub fn with_policy(policy: ConflictPolicy) -> Self {
        Self {
            policy,
            intent: None,
        }
    }

    /// Record a navigation intent produced by `emitter`.
    ///
    /// `emitter` is the owner name used in conflict diagnostics.
    pub fn record(&mut self, emitter: &str, navigation: Nav<R>) {
        match &self.intent {
            None => self.intent = Some((navigation, emitter.to_owned())),
            Some((existing, first_emitter)) => {
                if existing.same_intent(&navigation) {
                    return;
                }
                match self.policy {
                    ConflictPolicy::KeepFirst => {}
                    ConflictPolicy::Panic => panic!(
                        "conflicting navigation intents during one update: {} from `{}`, then {} from `{}`",
                        existing.kind(),
                        first_emitter,
                        navigation.kind(),
                        emitter,
                    ),
                }
            }
        }
    }

    /// The collected intent, if one was produced.
    pub fn intent(&self) -> Option<&Nav<R>> {
        self.intent.as_ref().map(|(intent, _)| intent)
    }

    /// The owner that emitted the collected intent.
    pub fn emitter(&self) -> Option<&str> {
        self.intent.as_ref().map(|(_, emitter)| emitter.as_str())
    }

    /// Consume the accumulator and return the resolved intent.
    pub fn into_intent(self) -> Option<Nav<R>> {
        self.intent.map(|(intent, _)| intent)
    }
}

/// The three channels of a command when consumed by a runtime.
pub type CommandParts<M, U, R> = (Task<M>, Vec<U>, Option<Nav<R>>);

/// The work returned by an owner's `init` or `update`.
///
/// A command carries three distinct channels:
///
/// - own tasks, whose results return to the owner as its own message type;
/// - upstream messages, addressed to ancestor layouts or the root state scope;
/// - at most one navigation intent.
///
/// The effect types (`U` for upstream messages, `R` for routes) are explicit so
/// any message type can return a command without a per-message trait impl.
/// Generated route tables export a concrete `Cmd<M>` alias fixing the app's
/// upstream and route types.
///
/// All channels are values. Tasks start only after the synchronous state
/// transition, upstream drain, and navigation resolution have completed.
#[must_use = "a Cmd must be returned to the runtime to take effect"]
pub struct Cmd<M, U = (), R = ()> {
    tasks: Task<M>,
    upstream: Vec<U>,
    navigation: Option<Nav<R>>,
}

impl<M: 'static, U, R> Cmd<M, U, R> {
    /// A command with no effects.
    pub fn none() -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: None,
        }
    }

    /// A command that runs an owner-owned task and delivers its result as `M`.
    pub fn task(task: Task<M>) -> Self {
        Self {
            tasks: task,
            upstream: Vec::new(),
            navigation: None,
        }
    }

    /// A command that sends one upstream message to an ancestor layout or the
    /// root state scope.
    ///
    /// The target owner is encoded by the app's upstream enum; `From` is
    /// implemented only for reachable owners, so an invalid target fails at
    /// compile time.
    pub fn send<T>(message: T) -> Self
    where
        U: From<T>,
    {
        Self {
            tasks: Task::none(),
            upstream: vec![message.into()],
            navigation: None,
        }
    }

    /// An alias for [`Cmd::push`] using the typed route value.
    pub fn navigate(route: R) -> Self {
        Self::push(route)
    }

    /// A command requesting a new history entry for `route`.
    pub fn push(route: R) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Push(route)),
        }
    }

    /// A command requesting replacement of the current history entry.
    pub fn replace(route: R) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Replace(route)),
        }
    }

    /// A command requesting a new history entry for an explicit target.
    ///
    /// Unlike [`Cmd::push`], the target's query string and fragment replace the
    /// current ones (an absent query or fragment clears it).
    pub fn push_to(target: NavTarget<R>) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::PushTo(target)),
        }
    }

    /// A command replacing the current history entry with an explicit target.
    ///
    /// Unlike [`Cmd::replace`], the target's query string and fragment replace
    /// the current ones (an absent query or fragment clears it).
    pub fn replace_to(target: NavTarget<R>) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::ReplaceTo(target)),
        }
    }

    /// A command asking the history implementation to move back one entry.
    pub fn back() -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Back),
        }
    }

    /// A command asking the history implementation to move forward one entry.
    pub fn forward() -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Forward),
        }
    }

    /// Add another owner task to this command.
    pub fn with_task(mut self, task: Task<M>) -> Self {
        self.tasks = self.tasks.chain(task);
        self
    }

    /// Add another upstream message to this command.
    pub fn with_upstream(mut self, upstream: U) -> Self {
        self.upstream.push(upstream);
        self
    }

    /// Number of task units carried by this command; zero means no tasks.
    pub fn task_units(&self) -> usize {
        self.tasks.units()
    }

    /// The upstream messages carried by this command.
    pub fn upstream(&self) -> &[U] {
        &self.upstream
    }

    /// The navigation intent carried by this command, if any.
    pub fn navigation(&self) -> Option<&Nav<R>> {
        self.navigation.as_ref()
    }

    /// Consume the command into its three channels.
    pub fn into_parts(self) -> CommandParts<M, U, R> {
        (self.tasks, self.upstream, self.navigation)
    }

    /// Combine commands, reporting an error if their navigation intents disagree.
    ///
    /// Tasks are batched in command order, upstream messages are appended in
    /// command order, and identical navigation intents are coalesced. A
    /// distinct second intent returns [`NavConflict`] carrying both intents.
    pub fn try_batch<I>(commands: I) -> Result<Self, NavConflict<R>>
    where
        R: PartialEq,
        I: IntoIterator<Item = Self>,
    {
        let mut tasks = Vec::new();
        let mut upstream = Vec::new();
        let mut navigation: Option<Nav<R>> = None;

        for command in commands {
            let (task, more_upstream, intent) = command.into_parts();
            if task.units() > 0 {
                tasks.push(task);
            }
            upstream.extend(more_upstream);
            if let Some(intent) = intent {
                match &navigation {
                    None => navigation = Some(intent),
                    Some(existing) if existing.same_intent(&intent) => {}
                    Some(_) => {
                        let first = navigation
                            .take()
                            .expect("navigation was checked as some above");
                        return Err(NavConflict {
                            first,
                            second: intent,
                        });
                    }
                }
            }
        }

        Ok(Self {
            tasks: if tasks.is_empty() {
                Task::none()
            } else {
                Task::batch(tasks)
            },
            upstream,
            navigation,
        })
    }

    /// Combine commands, enforcing the build's navigation conflict policy.
    ///
    /// In debug builds a conflicting second navigation intent panics at the
    /// call site. In release builds the first intent in resolution order is
    /// kept and later disagreeing intents are ignored. Tasks and upstream
    /// messages are always preserved.
    #[track_caller]
    pub fn batch<I>(commands: I) -> Self
    where
        R: PartialEq,
        I: IntoIterator<Item = Self>,
    {
        Self::batch_with_policy(commands, ConflictPolicy::for_build())
    }

    fn batch_with_policy<I>(commands: I, policy: ConflictPolicy) -> Self
    where
        R: PartialEq,
        I: IntoIterator<Item = Self>,
    {
        let mut tasks = Vec::new();
        let mut upstream = Vec::new();
        let mut navigation: Option<Nav<R>> = None;

        for command in commands {
            let (task, more_upstream, intent) = command.into_parts();
            if task.units() > 0 {
                tasks.push(task);
            }
            upstream.extend(more_upstream);
            if let Some(intent) = intent {
                match &navigation {
                    None => navigation = Some(intent),
                    Some(existing) if existing.same_intent(&intent) => {}
                    Some(existing) => match policy {
                        ConflictPolicy::KeepFirst => {}
                        ConflictPolicy::Panic => panic!(
                            "conflicting navigation intents passed to Cmd::batch: {} followed by {}",
                            existing.kind(),
                            intent.kind(),
                        ),
                    },
                }
            }
        }

        Self {
            tasks: if tasks.is_empty() {
                Task::none()
            } else {
                Task::batch(tasks)
            },
            upstream,
            navigation,
        }
    }

    /// Convert an owner's command into a command at a wrapping message type,
    /// preserving upstream messages and navigation intents.
    pub fn map_message<O>(self, message: impl FnMut(M) -> O + MaybeSend + 'static) -> Cmd<O, U, R>
    where
        M: MaybeSend + 'static,
        O: MaybeSend + 'static,
    {
        Cmd {
            tasks: self.tasks.map(message),
            upstream: self.upstream,
            navigation: self.navigation,
        }
    }

    /// Convert an owner's command through `Into` at a wrapping message type,
    /// preserving upstream messages and navigation intents.
    pub fn map_into<O>(self) -> Cmd<O, U, R>
    where
        M: Into<O> + MaybeSend + 'static,
        O: MaybeSend + 'static,
    {
        self.map_message(Into::into)
    }

    /// Convert an owner's command into a command at a wrapping owner.
    ///
    /// Task results are mapped with `message`, upstream messages with
    /// `upstream`, and navigation intents with `navigation`.
    pub fn map_owner<O, U2, R2>(
        self,
        message: impl FnMut(M) -> O + MaybeSend + 'static,
        mut upstream: impl FnMut(U) -> U2,
        navigation: impl FnMut(Nav<R>) -> Nav<R2>,
    ) -> Cmd<O, U2, R2>
    where
        M: MaybeSend + 'static,
        O: MaybeSend + 'static,
    {
        Cmd {
            tasks: self.tasks.map(message),
            upstream: self.upstream.into_iter().map(&mut upstream).collect(),
            navigation: self.navigation.map(navigation),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use iced_runtime::Task;

    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    enum Route {
        Home,
        Login,
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Upstream {
        Layout,
    }

    impl UpstreamTarget for Upstream {
        fn target_name(&self) -> &'static str {
            "layout"
        }
    }

    type Message = ();
    type TestCmd<T = Message> = Cmd<T, Upstream, Route>;

    #[test]
    fn nav_target_encodes_params_and_formats_query_components() {
        let target = NavTarget::new(Route::Home)
            .with_param("next", "/compose?from=deep#top")
            .with_fragment("#section");
        assert_eq!(
            target.query_string(),
            Some("next=%2Fcompose%3Ffrom%3Ddeep%23top")
        );
        assert_eq!(target.fragment(), Some("section"));

        let raw = NavTarget::new(Route::Home)
            .with_query("?filter=pinned")
            .with_param("q", "a b&c");
        assert_eq!(raw.query_string(), Some("filter=pinned&q=a+b%26c"));

        let cleared = target.with_query("").with_fragment("");
        assert_eq!(cleared.query_string(), None);
        assert_eq!(cleared.fragment(), None);
    }

    #[test]
    fn target_navigation_intents_compare_and_map_whole_targets() {
        let base = NavTarget::new(Route::Home).with_param("filter", "pinned");
        let same = NavTarget::new(Route::Home).with_param("filter", "pinned");
        let other_query = NavTarget::new(Route::Home).with_param("filter", "all");
        assert!(Nav::PushTo(base.clone()).same_intent(&Nav::PushTo(same.clone())));
        assert!(!Nav::PushTo(base.clone()).same_intent(&Nav::PushTo(other_query)));
        assert!(!Nav::PushTo(base.clone()).same_intent(&Nav::Push(Route::Home)));
        assert!(!Nav::PushTo(base.clone()).same_intent(&Nav::ReplaceTo(base.clone())));

        let mapped = Nav::PushTo(base).map(|_| Route::Login);
        assert_eq!(
            mapped,
            Nav::PushTo(NavTarget::new(Route::Login).with_param("filter", "pinned"))
        );
        assert_eq!(Nav::PushTo(same).kind(), "PushTo");
    }

    #[test]
    fn batch_panics_on_conflict_under_panic_policy() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            TestCmd::<Message>::batch_with_policy(
                [
                    TestCmd::<Message>::push(Route::Home),
                    TestCmd::<Message>::replace(Route::Login),
                ],
                ConflictPolicy::Panic,
            )
        }));
        assert!(result.is_err());
    }

    #[test]
    fn batch_keeps_first_under_release_policy_and_merges_other_channels() {
        let command = TestCmd::<Message>::batch_with_policy(
            [
                TestCmd::<Message>::push(Route::Home).with_task(Task::done(())),
                TestCmd::<Message>::replace(Route::Login).with_upstream(Upstream::Layout),
                TestCmd::<Message>::push(Route::Home),
            ],
            ConflictPolicy::KeepFirst,
        );

        assert_eq!(command.navigation(), Some(&Nav::Push(Route::Home)));
        assert_eq!(command.upstream(), &[Upstream::Layout]);
        assert_eq!(command.task_units(), 1);
    }

    #[test]
    fn nav_accumulator_keeps_first_under_release_policy() {
        let mut accumulator = NavAccumulator::with_policy(ConflictPolicy::KeepFirst);
        accumulator.record("page", Nav::Push(Route::Home));
        accumulator.record("layout", Nav::Replace(Route::Login));

        assert_eq!(accumulator.intent(), Some(&Nav::Push(Route::Home)));
        assert_eq!(accumulator.emitter(), Some("page"));
    }

    #[test]
    fn nav_accumulator_panics_with_emitters_under_panic_policy() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut accumulator = NavAccumulator::with_policy(ConflictPolicy::Panic);
            accumulator.record("page", Nav::Push(Route::Home));
            accumulator.record("layout", Nav::Replace(Route::Login));
        }));
        let message = *result.unwrap_err().downcast::<String>().unwrap();
        assert!(message.contains("page"), "{message}");
        assert!(message.contains("layout"), "{message}");
    }
}
