use sundae_core::{
    Cmd, MAX_UPSTREAM_WAVES, Nav, RuntimeApp, UpstreamTarget, drain_upstream_waves, run_turn,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct RankedMessage {
    rank: u32,
    owner: &'static str,
    id: &'static str,
}

impl UpstreamTarget for RankedMessage {
    fn target_rank(&self) -> u32 {
        self.rank
    }

    fn target_name(&self) -> &'static str {
        self.owner
    }
}

fn message(rank: u32, owner: &'static str, id: &'static str) -> RankedMessage {
    RankedMessage { rank, owner, id }
}

#[test]
fn empty_initial_wave_is_zero_waves() {
    let waves = drain_upstream_waves(Vec::<RankedMessage>::new(), &["page"], |_| {
        panic!("no message should be applied");
    })
    .unwrap();
    assert_eq!(waves, 0);
}

#[test]
fn waves_order_inner_targets_first_and_preserve_fifo_within_a_rank() {
    let initial = vec![
        message(0, "shared", "s1"),
        message(2, "inner", "i1"),
        message(1, "outer", "o1"),
        message(2, "inner", "i2"),
        message(0, "shared", "s2"),
    ];
    let mut applied = Vec::new();

    let waves = drain_upstream_waves(initial, &["page", "inner", "outer", "shared"], |item| {
        applied.push(item.id);
        Vec::new()
    })
    .unwrap();

    assert_eq!(waves, 1);
    assert_eq!(applied, ["i1", "i2", "o1", "s1", "s2"]);
}

#[test]
fn messages_emitted_by_an_ancestor_are_queued_for_the_next_wave() {
    let initial = vec![
        message(0, "shared", "s1"),
        message(2, "inner", "i1"),
        message(1, "outer", "o1"),
    ];
    let mut applied = Vec::new();

    let waves = drain_upstream_waves(initial, &["page", "inner", "outer", "shared"], |item| {
        applied.push(item.id);
        if item.id == "i1" {
            // Emitted during wave 1 but targeted at a higher-priority owner;
            // it must still wait for wave 2.
            vec![message(2, "inner", "from-i1")]
        } else {
            Vec::new()
        }
    })
    .unwrap();

    assert_eq!(waves, 2);
    assert_eq!(applied, ["i1", "o1", "s1", "from-i1"]);
}

#[test]
fn exactly_64_waves_are_allowed() {
    let mut applied = 0;
    drain_upstream_waves(vec![message(0, "shared", "0")], &["page"], |_| {
        applied += 1;
        if applied < MAX_UPSTREAM_WAVES {
            vec![message(0, "shared", "next")]
        } else {
            Vec::new()
        }
    })
    .unwrap();
    assert_eq!(applied, MAX_UPSTREAM_WAVES);
}

#[test]
fn exceeding_64_waves_reports_the_owner_chain() {
    let owners = ["page", "layout", "shared"];
    let mut applied = 0;
    let error = drain_upstream_waves(vec![message(0, "shared", "0")], &owners, |_| {
        applied += 1;
        vec![message(0, "shared", "next")]
    })
    .unwrap_err();

    assert_eq!(error.limit(), MAX_UPSTREAM_WAVES);
    assert_eq!(error.owners(), owners);
    assert_eq!(applied, MAX_UPSTREAM_WAVES);
    let text = error.to_string();
    assert!(text.contains("64"), "{text}");
    assert!(text.contains("page -> layout -> shared"), "{text}");
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopRoute;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopMsg;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopUpstream;

impl UpstreamTarget for LoopUpstream {
    fn target_rank(&self) -> u32 {
        0
    }

    fn target_name(&self) -> &'static str {
        "loop"
    }
}

struct LoopingApp {
    updates: usize,
}

impl RuntimeApp for LoopingApp {
    type Route = LoopRoute;
    type Upstream = LoopUpstream;
    type Message = LoopMsg;

    fn owner_chain(&self) -> Vec<String> {
        vec!["loop".to_owned(), "shared".to_owned()]
    }

    fn update(
        &mut self,
        _message: LoopMsg,
    ) -> (&'static str, Cmd<LoopMsg, LoopUpstream, LoopRoute>) {
        self.updates += 1;
        ("loop", Cmd::send(LoopUpstream))
    }

    fn deliver_upstream(
        &mut self,
        _upstream: LoopUpstream,
    ) -> Cmd<LoopMsg, LoopUpstream, LoopRoute> {
        self.updates += 1;
        Cmd::send(LoopUpstream)
    }

    fn resolve_navigation(
        &mut self,
        _navigation: Nav<LoopRoute>,
    ) -> Option<sundae_core::HistoryAction> {
        panic!("a looping drain has no navigation to resolve");
    }
}

#[test]
fn run_turn_propagates_wave_cap_with_app_owner_names() {
    let mut app = LoopingApp { updates: 0 };
    let result = run_turn(&mut app, LoopMsg);
    let error = match result {
        Ok(_) => panic!("the looping app must hit the wave cap"),
        Err(error) => error,
    };
    assert_eq!(error.owners(), ["loop", "shared"]);
    assert_eq!(error.limit(), MAX_UPSTREAM_WAVES);
    // One initial update plus 64 applied waves.
    assert_eq!(app.updates, MAX_UPSTREAM_WAVES + 1);
}

struct InitEffectsApp {
    log: std::cell::RefCell<Vec<&'static str>>,
    took_init: bool,
}

impl RuntimeApp for InitEffectsApp {
    type Route = LoopRoute;
    type Upstream = LoopUpstream;
    type Message = LoopMsg;

    fn owner_chain(&self) -> Vec<String> {
        vec!["page".to_owned(), "shared".to_owned()]
    }

    fn update(
        &mut self,
        _message: LoopMsg,
    ) -> (&'static str, Cmd<LoopMsg, LoopUpstream, LoopRoute>) {
        self.log.borrow_mut().push("update");
        ("page", Cmd::none())
    }

    fn deliver_upstream(
        &mut self,
        _upstream: LoopUpstream,
    ) -> Cmd<LoopMsg, LoopUpstream, LoopRoute> {
        self.log.borrow_mut().push("upstream");
        Cmd::none()
    }

    fn take_init_commands(&mut self) -> Vec<Cmd<LoopMsg, LoopUpstream, LoopRoute>> {
        if self.took_init {
            Vec::new()
        } else {
            self.took_init = true;
            self.log.borrow_mut().push("init");
            vec![Cmd::push(LoopRoute).with_upstream(LoopUpstream)]
        }
    }

    fn resolve_navigation(
        &mut self,
        _navigation: Nav<LoopRoute>,
    ) -> Option<sundae_core::HistoryAction> {
        self.log.borrow_mut().push("resolve");
        Some(sundae_core::HistoryAction::Replace("/init".to_owned()))
    }

    fn subscriptions(&self) -> sundae_core::Subscription<LoopMsg> {
        self.log.borrow_mut().push("subscriptions");
        sundae_core::Subscription::none()
    }
}

#[test]
fn init_commands_settle_before_subscriptions_and_report_history() {
    let mut app = InitEffectsApp {
        log: Default::default(),
        took_init: false,
    };

    let effects = run_turn(&mut app, LoopMsg).unwrap();
    assert_eq!(
        app.log.into_inner(),
        ["update", "init", "upstream", "resolve", "subscriptions"]
    );
    assert_eq!(
        effects.history_action(),
        Some(&sundae_core::HistoryAction::Replace("/init".to_owned()))
    );
}
