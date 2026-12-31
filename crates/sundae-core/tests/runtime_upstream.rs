use sundae_core::{
    Cmd, HistoryAction, MAX_INIT_NAVIGATION_HOPS, Nav, RuntimeApp, Subscription, UpstreamTarget,
    drain_upstream, run_turn,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Message {
    owner: &'static str,
    id: &'static str,
}

impl UpstreamTarget for Message {
    fn target_name(&self) -> &'static str {
        self.owner
    }
}

fn message(owner: &'static str, id: &'static str) -> Message {
    Message { owner, id }
}

#[test]
fn empty_initial_queue_applies_nothing() {
    let applied = drain_upstream(Vec::<Message>::new(), |_| {
        panic!("no message should be applied");
    });
    assert_eq!(applied, 0);
}

#[test]
fn messages_apply_in_emission_order_and_emitted_messages_join_the_tail() {
    let initial = vec![
        message("shared", "s1"),
        message("inner", "i1"),
        message("outer", "o1"),
    ];
    let mut applied = Vec::new();

    let count = drain_upstream(initial, |item| {
        applied.push(item.id);
        if item.id == "i1" {
            vec![message("shared", "from-i1")]
        } else {
            Vec::new()
        }
    });

    assert_eq!(count, 4);
    assert_eq!(applied, ["s1", "i1", "o1", "from-i1"]);
}

#[test]
fn a_long_upstream_chain_needs_no_artificial_cap() {
    let mut applied = 0;
    let count = drain_upstream(vec![message("shared", "0")], |_| {
        applied += 1;
        if applied < 200 {
            vec![message("shared", "next")]
        } else {
            Vec::new()
        }
    });
    assert_eq!(count, 200);
    assert_eq!(applied, 200);
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CascadeUpstream {
    Layout,
    Root(&'static str),
}

impl UpstreamTarget for CascadeUpstream {
    fn target_name(&self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Root(_) => "root",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CascadeRoute;

struct CascadeApp {
    log: Vec<String>,
}

impl RuntimeApp for CascadeApp {
    type Route = CascadeRoute;
    type Upstream = CascadeUpstream;
    type Message = ();

    fn owner_chain(&self) -> Vec<String> {
        vec!["page".to_owned(), "layout".to_owned(), "root".to_owned()]
    }

    fn update(&mut self, _message: ()) -> (&'static str, Cmd<(), CascadeUpstream, CascadeRoute>) {
        self.log.push("update:page".to_owned());
        // One command addresses a layout and the root scope; the layout also
        // emits an upstream message while handling its message.
        let command = Cmd::batch([
            Cmd::send(CascadeUpstream::Layout),
            Cmd::send(CascadeUpstream::Root("direct")),
        ]);
        ("page", command)
    }

    fn deliver_upstream(
        &mut self,
        upstream: CascadeUpstream,
    ) -> Cmd<(), CascadeUpstream, CascadeRoute> {
        match upstream {
            CascadeUpstream::Layout => {
                self.log.push("layout".to_owned());
                Cmd::send(CascadeUpstream::Root("from-layout"))
            }
            CascadeUpstream::Root(label) => {
                self.log.push(format!("root:{label}"));
                Cmd::none()
            }
        }
    }

    fn resolve_navigation(&mut self, _navigation: Nav<CascadeRoute>) -> Option<HistoryAction> {
        panic!("this turn requests no navigation");
    }
}

#[test]
fn page_layout_root_cascade_and_mixed_targets_settle_in_one_turn() {
    let mut app = CascadeApp { log: Vec::new() };
    let effects = run_turn(&mut app, ()).unwrap();
    assert_eq!(effects.tasks().units(), 0);
    assert_eq!(
        app.log,
        ["update:page", "layout", "root:direct", "root:from-layout"]
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopRoute;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopMsg;

#[derive(Clone, Debug, PartialEq, Eq)]
struct LoopUpstream;

impl UpstreamTarget for LoopUpstream {
    fn target_name(&self) -> &'static str {
        "loop"
    }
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

    fn resolve_navigation(&mut self, _navigation: Nav<LoopRoute>) -> Option<HistoryAction> {
        self.log.borrow_mut().push("resolve");
        Some(HistoryAction::Replace("/init".to_owned()))
    }

    fn subscriptions(&self) -> Subscription<LoopMsg> {
        self.log.borrow_mut().push("subscriptions");
        Subscription::none()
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
        Some(&HistoryAction::Replace("/init".to_owned()))
    );
}

struct InitLoopApp {
    resolves: usize,
}

impl RuntimeApp for InitLoopApp {
    type Route = LoopRoute;
    type Upstream = LoopUpstream;
    type Message = LoopMsg;

    fn owner_chain(&self) -> Vec<String> {
        vec!["page".to_owned(), "layout".to_owned(), "shared".to_owned()]
    }

    fn update(
        &mut self,
        _message: LoopMsg,
    ) -> (&'static str, Cmd<LoopMsg, LoopUpstream, LoopRoute>) {
        ("page", Cmd::none())
    }

    fn deliver_upstream(
        &mut self,
        _upstream: LoopUpstream,
    ) -> Cmd<LoopMsg, LoopUpstream, LoopRoute> {
        Cmd::none()
    }

    fn take_init_commands(&mut self) -> Vec<Cmd<LoopMsg, LoopUpstream, LoopRoute>> {
        vec![Cmd::push(LoopRoute)]
    }

    fn resolve_navigation(&mut self, _navigation: Nav<LoopRoute>) -> Option<HistoryAction> {
        self.resolves += 1;
        Some(HistoryAction::Replace("/loop".to_owned()))
    }
}

#[test]
fn init_navigation_hops_are_bounded_and_name_the_owner_chain() {
    let mut app = InitLoopApp { resolves: 0 };
    let error = match run_turn(&mut app, LoopMsg) {
        Ok(_) => panic!("the init loop must exceed its hop limit"),
        Err(error) => error,
    };

    assert_eq!(error.limit(), MAX_INIT_NAVIGATION_HOPS);
    assert_eq!(error.owners(), ["page", "layout", "shared"]);
    assert_eq!(app.resolves, MAX_INIT_NAVIGATION_HOPS);
    let text = error.to_string();
    assert!(text.contains("64"), "{text}");
    assert!(text.contains("page -> layout -> shared"), "{text}");
}
