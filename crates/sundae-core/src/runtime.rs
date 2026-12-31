use std::fmt;

use iced_futures::Subscription;
use iced_runtime::Task;

use crate::asset::{AssetStrategy, Cwd};
use crate::{
    Cmd, Driver, HistoryAction, HistoryEvent, Nav, NavAccumulator, OwnerMessage, UpstreamTarget,
};

/// Maximum number of synchronous ancestor-message waves in one root update.
pub const MAX_UPSTREAM_WAVES: usize = 64;

/// The upstream wave cap was exceeded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveLimitExceeded {
    limit: usize,
    owners: Vec<String>,
}

impl WaveLimitExceeded {
    /// The wave limit that was reached.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// The owner chain names captured when the limit was exceeded.
    pub fn owners(&self) -> &[String] {
        &self.owners
    }
}

impl fmt::Display for WaveLimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "upstream messages exceeded {} synchronous waves (owner chain: {})",
            self.limit,
            self.owners.join(" -> ")
        )
    }
}

impl std::error::Error for WaveLimitExceeded {}

/// Apply upstream messages in synchronous waves until no more are produced.
///
/// `initial` is the first wave emitted by the root update. Within a wave,
/// messages are applied FIFO with targets ordered innermost first: a stable
/// sort by descending [`UpstreamTarget::target_rank`] keeps FIFO order among
/// equal ranks. Messages emitted by an owner while a wave is being applied are
/// queued for the next wave, never applied inline in the current wave.
///
/// A wave that would exceed [`MAX_UPSTREAM_WAVES`] returns
/// [`WaveLimitExceeded`] naming `owners`; the closure's return value is the
/// next wave produced by the owner that handled the message.
///
/// Returns the number of waves applied (`0` when `initial` is empty).
pub fn drain_upstream_waves<U: UpstreamTarget>(
    initial: Vec<U>,
    owners: &[&str],
    mut apply: impl FnMut(U) -> Vec<U>,
) -> Result<usize, WaveLimitExceeded> {
    if initial.is_empty() {
        return Ok(0);
    }

    let mut wave = initial;
    let mut waves = 0;

    loop {
        if waves == MAX_UPSTREAM_WAVES {
            return Err(WaveLimitExceeded {
                limit: MAX_UPSTREAM_WAVES,
                owners: owners.iter().map(|owner| (*owner).to_owned()).collect(),
            });
        }

        waves += 1;
        // Stable sort: rank descending, FIFO within the same target rank.
        wave.sort_by_key(|message| std::cmp::Reverse(message.target_rank()));

        let mut next = Vec::new();
        for message in wave.drain(..) {
            next.extend(apply(message));
        }

        if next.is_empty() {
            return Ok(waves);
        }
        wave = next;
    }
}

/// The application boundary driven by [`run_turn`].
///
/// Generated application glue implements this trait: it maps a root message or
/// upstream message to the owning page, layout, or shared domain, invokes that
/// owner's update with extractors, and lifts the returned owner command into a
/// command over the root message type. The fixture tests implement the same
/// trait without any iced widgets or generated code.
pub trait RuntimeApp: Sized {
    /// The generated route value type.
    type Route: PartialEq + 'static;

    /// The app-level message type. Its associated upstream type is the closed
    /// app-level upstream envelope and its route type is [`RuntimeApp::Route`].
    type Message: OwnerMessage<Route = Self::Route>;

    /// Owner names, innermost first, used in wave-limit diagnostics.
    fn owner_chain(&self) -> Vec<String>;

    /// Dispatch a root message to its owner, returning that owner's name for
    /// navigation conflict diagnostics along with the lifted command.
    fn update(&mut self, message: Self::Message) -> (&'static str, Cmd<Self::Message>);

    /// Deliver one upstream message to its owner and return the lifted command.
    fn deliver_upstream(
        &mut self,
        upstream: <Self::Message as OwnerMessage>::Upstream,
    ) -> Cmd<Self::Message>;

    /// Take commands produced by owner `init` functions while mounting.
    ///
    /// Generated runtimes surface their pending init commands here so one turn
    /// settles update and mount effects in the same order before collecting
    /// subscriptions.
    fn take_init_commands(&mut self) -> Vec<Cmd<Self::Message>> {
        Vec::new()
    }

    /// Resolve the single navigation intent after the upstream drain.
    ///
    /// Guards run here, observing all state changes produced by the update and
    /// the drain. The app mounts or unmounts instances and reports the history
    /// operation the target driver should apply. Guard redirects resolve to a
    /// replacement, and `Back`/`Forward` ask the driver to move without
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

    /// Build the app with the host's asset strategy.
    fn create_with_assets(assets: Box<dyn AssetStrategy>) -> Self;

    /// Build the app with default shared state and the working-directory asset
    /// strategy.
    fn create() -> Self {
        Self::create_with_assets(Box::new(Cwd))
    }

    /// Resolve and mount a location, such as the driver's initial path.
    fn visit(&mut self, location: &str);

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
    ) -> Result<TurnEffects<Self::Message>, WaveLimitExceeded>;

    /// Apply any pending resolved history operation to `driver`.
    fn flush_history(&mut self, driver: &mut impl Driver);

    /// Render the active page and layout chain as a message-mapped element.
    fn view(&self) -> Option<Self::View<'_>>;
}

/// The effects produced by one completed turn, ready for the target runtime.
///
/// Tasks and subscriptions are returned only after the synchronous update, the
/// ancestor wave drain, and navigation resolution have completed. The target
/// starts `tasks` then `subscriptions` when it receives them from the runtime.
pub struct TurnEffects<M: OwnerMessage> {
    tasks: Task<M>,
    subscriptions: Subscription<M>,
    history: Option<HistoryAction>,
}

impl<M: OwnerMessage> TurnEffects<M> {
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
/// 2. drain ancestor messages in synchronous waves (innermost first, shared
///    last, 64-wave cap);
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
) -> Result<TurnEffects<A::Message>, WaveLimitExceeded> {
    let owners = app.owner_chain();
    let owner_refs: Vec<&str> = owners.iter().map(String::as_str).collect();

    let mut navigation = NavAccumulator::new();
    let mut tasks: Vec<Task<A::Message>> = Vec::new();

    let (initial_owner, command) = app.update(message);
    settle_commands(
        [(command, initial_owner)],
        &owner_refs,
        &mut navigation,
        &mut tasks,
        |upstream| app.deliver_upstream(upstream),
    )?;

    let mut history = match navigation.into_intent() {
        Some(intent) => app.resolve_navigation(intent),
        None => None,
    };

    if let Some(init_history) = settle_init_effects(app, &owner_refs, &mut tasks)? {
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

/// Absorb a batch of commands, drain the upstream messages they emit in
/// synchronous waves, and fold every resulting task and navigation intent into
/// the shared turn accumulators.
pub(crate) fn settle_commands<M: OwnerMessage>(
    commands: impl IntoIterator<Item = (Cmd<M>, &'static str)>,
    owner_refs: &[&str],
    navigation: &mut NavAccumulator<M::Route>,
    tasks: &mut Vec<Task<M>>,
    mut deliver: impl FnMut(M::Upstream) -> Cmd<M>,
) -> Result<(), WaveLimitExceeded> {
    let mut upstream = Vec::new();
    for (command, emitter) in commands {
        upstream.extend(absorb(command, emitter, navigation, tasks));
    }

    drain_upstream_waves(upstream, owner_refs, |upstream| {
        let owner = upstream.target_name();
        let command = deliver(upstream);
        absorb(command, owner, navigation, tasks)
    })?;
    Ok(())
}

/// Settle commands produced by owner `init` functions and the navigation they
/// request, repeating while mounting owners produces more init commands.
pub(crate) fn settle_init_effects<A: RuntimeApp>(
    app: &mut A,
    owner_refs: &[&str],
    tasks: &mut Vec<Task<A::Message>>,
) -> Result<Option<HistoryAction>, WaveLimitExceeded> {
    let mut history = None;
    for _ in 0..MAX_UPSTREAM_WAVES {
        let commands = app.take_init_commands();
        if commands.is_empty() {
            break;
        }
        let mut navigation = NavAccumulator::new();
        settle_commands(
            commands.into_iter().map(|command| (command, "init")),
            owner_refs,
            &mut navigation,
            tasks,
            |upstream| app.deliver_upstream(upstream),
        )?;
        if let Some(intent) = navigation.into_intent()
            && let Some(action) = app.resolve_navigation(intent)
        {
            history = Some(action);
        }
    }
    Ok(history)
}

fn absorb<M: OwnerMessage>(
    command: Cmd<M>,
    emitter: &'static str,
    navigation: &mut NavAccumulator<M::Route>,
    tasks: &mut Vec<Task<M>>,
) -> Vec<M::Upstream> {
    let (task, upstream, intent) = command.into_parts();
    if task.units() > 0 {
        tasks.push(task);
    }
    if let Some(intent) = intent {
        navigation.record(emitter, intent);
    }
    upstream
}
