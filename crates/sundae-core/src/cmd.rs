use std::fmt;

use iced_futures::MaybeSend;
use iced_runtime::Task;

/// Where an upstream message sits in the ancestor chain for wave ordering.
///
/// Generated upstream enums implement this trait. A larger rank is applied
/// earlier in a synchronous wave (innermost layout first); the app shared
/// owner uses rank `0` so it is applied last. The name is carried for
/// diagnostics such as conflicting navigation intents and wave-limit errors.
pub trait UpstreamTarget {
    /// Ordering rank within one wave; higher ranks are applied first.
    fn target_rank(&self) -> u32;

    /// Human-readable owner name for diagnostics.
    fn target_name(&self) -> &'static str;
}

/// A message type belonging to one owner, linked to its app-specific effects.
///
/// `Cmd<M>` needs to carry upstream messages and typed navigation without
/// knowing the application's generated upstream or route types. This trait
/// supplies both as associated types, so dispatch remains a closed, typed
/// enum rather than a runtime lookup or `Box<dyn Any>`.
pub trait OwnerMessage: MaybeSend + 'static {
    /// The closed set of messages this owner may send to ancestors or shared
    /// state. Generated upstream enums implement [`UpstreamTarget`].
    type Upstream: UpstreamTarget;

    /// The generated route value used by navigation intents.
    type Route: PartialEq + 'static;
}

/// A navigation intent carried by a command.
///
/// Routes are generated values; `Back` and `Forward` ask the history implementation to
/// move and wait for the resulting history event.
#[derive(Clone, Debug, PartialEq)]
pub enum Nav<R> {
    /// Push a new history entry for the route.
    Push(R),
    /// Replace the current history entry with the route.
    Replace(R),
    /// Move back one history entry.
    Back,
    /// Move forward one history entry.
    Forward,
}

impl<R: PartialEq> Nav<R> {
    /// Whether two intents are the same request and can be coalesced.
    ///
    /// `Push(a)` and `Replace(a)` disagree even when they name the same route.
    pub fn same_intent(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Push(first), Self::Push(second))
            | (Self::Replace(first), Self::Replace(second)) => first == second,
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
            Self::Back => "Back",
            Self::Forward => "Forward",
        }
    }

    /// Map the route value while preserving the intent kind.
    pub fn map<O>(self, f: impl FnOnce(R) -> O) -> Nav<O> {
        match self {
            Self::Push(route) => Nav::Push(f(route)),
            Self::Replace(route) => Nav::Replace(f(route)),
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
pub type CommandParts<M> = (
    Task<M>,
    Vec<<M as OwnerMessage>::Upstream>,
    Option<Nav<<M as OwnerMessage>::Route>>,
);

/// The work returned by an owner's `init` or `update`.
///
/// A command carries three distinct channels:
///
/// - own tasks, whose results return to the owner as its own message type;
/// - upstream messages, addressed to ancestor layouts or app shared state;
/// - at most one navigation intent.
///
/// All channels are values. Tasks start only after the synchronous state
/// transition, ancestor wave drain, and navigation resolution have completed.
#[must_use = "a Cmd must be returned to the runtime to take effect"]
pub struct Cmd<M: OwnerMessage> {
    tasks: Task<M>,
    upstream: Vec<M::Upstream>,
    navigation: Option<Nav<M::Route>>,
}

impl<M: OwnerMessage> Cmd<M> {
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

    /// A command that sends one upstream message to an ancestor or shared owner.
    ///
    /// The target owner is encoded by the generated `M::Upstream` enum; `From`
    /// is implemented only for reachable owners, so an invalid target fails at
    /// compile time.
    pub fn send<U>(message: U) -> Self
    where
        M::Upstream: From<U>,
    {
        Self {
            tasks: Task::none(),
            upstream: vec![message.into()],
            navigation: None,
        }
    }

    /// An alias for [`Cmd::push`] using the typed route value.
    pub fn navigate(route: M::Route) -> Self {
        Self::push(route)
    }

    /// A command requesting a new history entry for `route`.
    pub fn push(route: M::Route) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Push(route)),
        }
    }

    /// A command requesting replacement of the current history entry.
    pub fn replace(route: M::Route) -> Self {
        Self {
            tasks: Task::none(),
            upstream: Vec::new(),
            navigation: Some(Nav::Replace(route)),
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
    pub fn with_upstream(mut self, upstream: M::Upstream) -> Self {
        self.upstream.push(upstream);
        self
    }

    /// Number of task units carried by this command; zero means no tasks.
    pub fn task_units(&self) -> usize {
        self.tasks.units()
    }

    /// The upstream messages carried by this command.
    pub fn upstream(&self) -> &[M::Upstream] {
        &self.upstream
    }

    /// The navigation intent carried by this command, if any.
    pub fn navigation(&self) -> Option<&Nav<M::Route>> {
        self.navigation.as_ref()
    }

    /// Consume the command into its three channels.
    pub fn into_parts(self) -> CommandParts<M> {
        (self.tasks, self.upstream, self.navigation)
    }

    /// Combine commands, reporting an error if their navigation intents disagree.
    ///
    /// Tasks are batched in command order, upstream messages are appended in
    /// command order, and identical navigation intents are coalesced. A
    /// distinct second intent returns [`NavConflict`] carrying both intents.
    pub fn try_batch<I>(commands: I) -> Result<Self, NavConflict<M::Route>>
    where
        I: IntoIterator<Item = Self>,
    {
        let mut tasks = Vec::new();
        let mut upstream = Vec::new();
        let mut navigation: Option<Nav<M::Route>> = None;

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
        I: IntoIterator<Item = Self>,
    {
        Self::batch_with_policy(commands, ConflictPolicy::for_build())
    }

    fn batch_with_policy<I>(commands: I, policy: ConflictPolicy) -> Self
    where
        I: IntoIterator<Item = Self>,
    {
        let mut tasks = Vec::new();
        let mut upstream = Vec::new();
        let mut navigation: Option<Nav<M::Route>> = None;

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

    /// Convert an owner's command into a command at a wrapping owner that
    /// shares the same upstream and route types.
    ///
    /// Only task result messages change; upstream messages and navigation
    /// intents are preserved unchanged.
    pub fn map_message<O>(self, message: impl FnMut(M) -> O + MaybeSend + 'static) -> Cmd<O>
    where
        O: OwnerMessage<Upstream = M::Upstream, Route = M::Route>,
    {
        Cmd {
            tasks: self.tasks.map(message),
            upstream: self.upstream,
            navigation: self.navigation,
        }
    }

    /// Convert an owner's command into a command at a wrapping message type
    /// through `Into`, preserving upstream messages and navigation intents.
    ///
    /// Generated glue uses this to lift page, layout, and domain commands
    /// into their wrapper enums without repeating a mapping closure per arm.
    pub fn map_into<O>(self) -> Cmd<O>
    where
        O: OwnerMessage<Upstream = M::Upstream, Route = M::Route>,
        M: Into<O>,
    {
        self.map_message(Into::into)
    }

    /// Convert an owner's command into a command at a wrapping owner.
    ///
    /// Generated glue uses this to lift a page, layout, or domain command into
    /// the app-level message and upstream enums: own task results are mapped
    /// with `message`, upstream messages with `upstream`, and navigation
    /// intents with `navigation`.
    pub fn map_owner<O: OwnerMessage>(
        self,
        message: impl FnMut(M) -> O + MaybeSend + 'static,
        upstream: impl FnMut(M::Upstream) -> O::Upstream,
        navigation: impl FnMut(Nav<M::Route>) -> Nav<O::Route>,
    ) -> Cmd<O> {
        Cmd {
            tasks: self.tasks.map(message),
            upstream: self.upstream.into_iter().map(upstream).collect(),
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
        fn target_rank(&self) -> u32 {
            1
        }

        fn target_name(&self) -> &'static str {
            "layout"
        }
    }

    struct Message;

    impl OwnerMessage for Message {
        type Upstream = Upstream;
        type Route = Route;
    }

    #[test]
    fn batch_panics_on_conflict_under_panic_policy() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            Cmd::<Message>::batch_with_policy(
                [
                    Cmd::<Message>::push(Route::Home),
                    Cmd::<Message>::replace(Route::Login),
                ],
                ConflictPolicy::Panic,
            )
        }));
        assert!(result.is_err());
    }

    #[test]
    fn batch_keeps_first_under_release_policy_and_merges_other_channels() {
        let command = Cmd::<Message>::batch_with_policy(
            [
                Cmd::<Message>::push(Route::Home).with_task(Task::done(Message)),
                Cmd::<Message>::replace(Route::Login).with_upstream(Upstream::Layout),
                Cmd::<Message>::push(Route::Home),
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
