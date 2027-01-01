use std::fmt;

use iced_futures::Subscription;
use iced_runtime::Task;

use iced_futures::MaybeSend;

use crate::{Cmd, History, HistoryAction, HistoryEvent, Nav, NavAccumulator, UpstreamTarget};

/// Maximum number of init-driven navigation settlements in one root update.
///
/// Upstream messages need no cap: they only travel to strict ancestors in a
/// static tree, so a drain always terminates. Init commands are different: an
/// init may navigate, which can mount an owner whose init navigates again.
pub const MAX_INIT_NAVIGATION_HOPS: usize = 64;

/// Owner `init` commands kept navigating past the per-turn hop limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitNavigationLimitExceeded {
    limit: usize,
    owners: Vec<String>,
}

impl InitNavigationLimitExceeded {
    /// The hop limit that was reached.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The owner chain names captured when the limit was reached.
    pub fn owners(&self) -> &[String] {
        &self.owners
    }
}

impl fmt::Display for InitNavigationLimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "owner init commands exceeded {} navigation hops (owner chain: {})",
            self.limit,
            self.owners.join(" -> ")
        )
    }
}

impl std::error::Error for InitNavigationLimitExceeded {}

/// Apply upstream messages synchronously in emission order.
///
/// Messages are popped FIFO from `initial`; the closure returns any messages
/// the handling owner emitted, which join the tail of the same queue. The
/// drain always terminates because upstream messages only address strict
/// ancestors in a static tree. Returns the number of messages applied.
pub fn drain_upstream<U: UpstreamTarget>(
    initial: Vec<U>,
    mut apply: impl FnMut(U) -> Vec<U>,
) -> usize {
    let mut queue = std::collections::VecDeque::from(initial);
    let mut applied = 0;
    while let Some(message) = queue.pop_front() {
        applied += 1;
        queue.extend(apply(message));
    }
    applied
}

/// The application boundary driven by [`run_turn`].
///
/// Generated application glue implements this trait: it maps a root message or
/// upstream message to the owning page, layout, or root state scope, invokes that
/// owner's update with extractors, and lifts the returned owner command into a
/// command over the root message type. The fixture tests implement the same
/// trait without any iced widgets or generated code.
#[allow(clippy::type_complexity)]
pub trait RuntimeApp: Sized {
    /// The generated route value type.
    type Route: PartialEq + 'static;

    /// The closed app-level upstream message envelope.
    type Upstream: UpstreamTarget + 'static;

    /// The app-level message type.
    type Message: MaybeSend + 'static;

    /// Owner names, innermost first, used in diagnostics.
    fn owner_chain(&self) -> Vec<String>;

    /// Dispatch a root message to its owner, returning that owner's name for
    /// navigation conflict diagnostics along with the lifted command.
    fn update(
        &mut self,
        message: Self::Message,
    ) -> (
        &'static str,
        Cmd<Self::Message, Self::Upstream, Self::Route>,
    );

    /// Deliver one upstream message to its owner and return the lifted command.
    fn deliver_upstream(
        &mut self,
        upstream: Self::Upstream,
    ) -> Cmd<Self::Message, Self::Upstream, Self::Route>;

    /// Take commands produced by owner `init` functions while mounting.
    ///
    /// Generated runtimes surface their pending init commands here so one turn
    /// settles update and mount effects in the same order before collecting
    /// subscriptions.
    fn take_init_commands(&mut self) -> Vec<Cmd<Self::Message, Self::Upstream, Self::Route>> {
        Vec::new()
    }

    /// Resolve the single navigation intent after the upstream drain.
    ///
    /// Guards run here, observing all state changes produced by the update and
    /// the drain. The app mounts or unmounts instances and reports the history
    /// operation the host history implementation should apply. Guard redirects resolve to a
    /// replacement, and `Back`/`Forward` ask the history to move without
    /// remounting until the resulting history event arrives.
    fn resolve_navigation(&mut self, navigation: Nav<Self::Route>) -> Option<HistoryAction>;

    /// Collect the subscriptions for the current owner chain.
    ///
    /// Called after navigation resolution so page and layout subscriptions
    /// reflect any remounts the navigation performed.
    fn subscriptions(&self) -> Subscription<Self::Message> {
        Subscription::none()
    }
}

/// The application boundary driven by a platform host (native window or browser canvas).
///
/// Generated `routes!` applications implement this trait so target crates can
/// run the app without every project copying an iced host loop. The rendered
/// view type is an associated type so this crate stays independent of
/// `iced_widget`; the facade's element type satisfies it.
pub trait HostedApp: RuntimeApp + 'static {
    /// The rendered element type for one borrow of the app.
    type View<'a>
    where
        Self: 'a;

    /// Build the app with default shared state.
    fn create() -> Self;

    /// Resolve and mount a location, such as the history's initial path.
    ///
    /// A guard redirect during `visit` records a pending
    /// [`HistoryAction::Replace`]; call [`HostedApp::visit_and_flush`] with the
    /// host history to apply it.
    fn visit(&mut self, location: &str);

    /// Resolve the history's current location and apply any history action the
    /// resolution produced.
    ///
    /// Equivalent to `visit(&history.current_path())` followed by
    /// `flush_history(history)`. Hosts should use this at startup so an
    /// initial guard redirect or init navigation replaces the recorded
    /// location instead of leaving history at the denied one.
    fn visit_and_flush(&mut self, history: &mut impl History) {
        let location = history.current_path();
        self.visit(&location);
        self.flush_history(history);
    }

    /// The current resolved location including preserved query and fragment.
    fn location(&self) -> Option<String>;

    /// Drain tasks produced by page/layout `init` during navigation.
    fn take_pending_tasks(&mut self) -> Task<Self::Message>;

    /// Apply an external history event.
    fn handle_history_event(&mut self, event: &HistoryEvent);

    /// Run one complete turn and report any history action through
    /// [`HostedApp::flush_history`].
    fn update_with_effects(
        &mut self,
        message: Self::Message,
    ) -> Result<TurnEffects<Self::Message>, InitNavigationLimitExceeded>;

    /// Apply any pending resolved history operation to `history`.
    fn flush_history(&mut self, history: &mut impl History);

    /// Render the active page and layout chain as a message-mapped element.
    fn view(&self) -> Option<Self::View<'_>>;
}

/// The effects produced by one completed turn, ready for the target runtime.
///
/// Tasks and subscriptions are returned only after the synchronous update, the
/// upstream drain, and navigation resolution have completed. The target
/// starts `tasks` then `subscriptions` when it receives them from the runtime.
pub struct TurnEffects<M> {
    tasks: Task<M>,
    subscriptions: Subscription<M>,
    history: Option<HistoryAction>,
}

impl<M: 'static> TurnEffects<M> {
    /// Split the effects into the combined task and the subscription.
    pub fn into_parts(self) -> (Task<M>, Subscription<M>) {
        (self.tasks, self.subscriptions)
    }

    /// The combined task carrying every owner's collected tasks.
    pub fn tasks(&self) -> &Task<M> {
        &self.tasks
    }

    /// The collected subscription.
    pub fn subscriptions(&self) -> &Subscription<M> {
        &self.subscriptions
    }

    /// The history operation resolved by this turn, if any.
    pub fn history_action(&self) -> Option<&HistoryAction> {
        self.history.as_ref()
    }

    /// Take the history operation resolved by this turn, if any.
    pub fn take_history_action(&mut self) -> Option<HistoryAction> {
        self.history.take()
    }

    /// Attach additional tasks (for example page/layout initialization tasks
    /// produced during navigation resolution) to this turn's effects.
    pub fn with_tasks(mut self, tasks: Task<M>) -> Self {
        self.tasks = Task::batch([self.tasks, tasks]);
        self
    }

    /// Replace the history action reported by this turn.
    pub fn with_history_action(mut self, history: Option<HistoryAction>) -> Self {
        self.history = history;
        self
    }
}

/// Run one complete synchronous turn in the fixed runtime order:
///
/// 1. dispatch the incoming message to its owner and collect that command;
/// 2. drain upstream messages synchronously in emission order, applying
///    messages emitted by ancestors to the tail of the same queue;
/// 3. resolve the single navigation intent once, after the drain, so guards
///    observe updated state;
/// 4. settle any commands produced by owners initialized while mounting,
///    resolving navigation they request until no init commands remain;
/// 5. collect subscriptions and return tasks plus subscriptions to the target.
///
/// Task results are not awaited here. They arrive later as new root messages,
/// which the target delivers to another call to `run_turn`.
pub fn run_turn<A: RuntimeApp>(
    app: &mut A,
    message: A::Message,
) -> Result<TurnEffects<A::Message>, InitNavigationLimitExceeded> {
    let mut navigation = NavAccumulator::new();
    let mut tasks: Vec<Task<A::Message>> = Vec::new();

    let (initial_owner, command) = app.update(message);
    settle_commands(
        [(command, initial_owner)],
        &mut navigation,
        &mut tasks,
        |upstream| app.deliver_upstream(upstream),
    );

    let mut history = match navigation.into_intent() {
        Some(intent) => app.resolve_navigation(intent),
        None => None,
    };

    if let Some(init_history) = settle_init_effects(app, &mut tasks)? {
        history = Some(init_history);
    }

    let subscriptions = app.subscriptions();
    let tasks = if tasks.is_empty() {
        Task::none()
    } else {
        Task::batch(tasks)
    };

    Ok(TurnEffects {
        tasks,
        subscriptions,
        history,
    })
}

/// Absorb a batch of commands, drain the upstream messages they emit
/// synchronously, and fold every resulting task and navigation intent into
/// the shared turn accumulators.
pub(crate) fn settle_commands<M: 'static, U, R>(
    commands: impl IntoIterator<Item = (Cmd<M, U, R>, &'static str)>,
    navigation: &mut NavAccumulator<R>,
    tasks: &mut Vec<Task<M>>,
    mut deliver: impl FnMut(U) -> Cmd<M, U, R>,
) where
    U: UpstreamTarget,
    R: PartialEq,
{
    let mut upstream = Vec::new();
    for (command, emitter) in commands {
        upstream.extend(absorb(command, emitter, navigation, tasks));
    }

    drain_upstream(upstream, |upstream| {
        let owner = upstream.target_name();
        let command = deliver(upstream);
        absorb(command, owner, navigation, tasks)
    });
}

/// Settle commands produced by owner `init` functions and the navigation they
/// request, repeating while mounting owners produces more init commands.
pub(crate) fn settle_init_effects<A: RuntimeApp>(
    app: &mut A,
    tasks: &mut Vec<Task<A::Message>>,
) -> Result<Option<HistoryAction>, InitNavigationLimitExceeded> {
    let mut history = None;
    for hop in 0..=MAX_INIT_NAVIGATION_HOPS {
        let commands = app.take_init_commands();
        if commands.is_empty() {
            return Ok(history);
        }
        if hop == MAX_INIT_NAVIGATION_HOPS {
            return Err(InitNavigationLimitExceeded {
                limit: MAX_INIT_NAVIGATION_HOPS,
                owners: app.owner_chain(),
            });
        }
        let mut navigation = NavAccumulator::new();
        settle_commands(
            commands.into_iter().map(|command| (command, "init")),
            &mut navigation,
            tasks,
            |upstream| app.deliver_upstream(upstream),
        );
        if let Some(intent) = navigation.into_intent()
            && let Some(action) = app.resolve_navigation(intent)
        {
            history = Some(action);
        }
    }
    unreachable!("init hop loop returns or errors at the limit")
}

fn absorb<M: 'static, U, R: PartialEq>(
    command: Cmd<M, U, R>,
    emitter: &'static str,
    navigation: &mut NavAccumulator<R>,
    tasks: &mut Vec<Task<M>>,
) -> Vec<U> {
    let (task, upstream, intent) = command.into_parts();
    if task.units() > 0 {
        tasks.push(task);
    }
    if let Some(intent) = intent {
        navigation.record(emitter, intent);
    }
    upstream
}
