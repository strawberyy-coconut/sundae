mod support;

#[cfg(debug_assertions)]
use std::panic::{AssertUnwindSafe, catch_unwind};

use sundae_core::{Cmd, Nav, OwnerMessage, Task, UpstreamTarget};
use support::collect_task;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Route {
    Home,
    Login,
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum SharedMsg {
    A,
    B,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LayoutMsg {
    Banner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Upstream {
    Shared(SharedMsg),
    Layout(LayoutMsg),
}

impl From<SharedMsg> for Upstream {
    fn from(message: SharedMsg) -> Self {
        Self::Shared(message)
    }
}

impl From<LayoutMsg> for Upstream {
    fn from(message: LayoutMsg) -> Self {
        Self::Layout(message)
    }
}

impl UpstreamTarget for Upstream {
    fn target_rank(&self) -> u32 {
        match self {
            Self::Layout(_) => 1,
            Self::Shared(_) => 0,
        }
    }

    fn target_name(&self) -> &'static str {
        match self {
            Self::Layout(_) => "layout",
            Self::Shared(_) => "shared",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Msg(u32);

impl OwnerMessage for Msg {
    type Upstream = Upstream;
    type Route = Route;
}

type TestCmd = Cmd<Msg>;

#[test]
fn none_has_no_effects_and_constructors_fill_one_channel() {
    let none = TestCmd::none();
    assert_eq!(none.task_units(), 0);
    assert!(none.upstream().is_empty());
    assert_eq!(none.navigation(), None);

    let task = TestCmd::task(Task::done(Msg(1)));
    assert_eq!(task.task_units(), 1);
    assert!(task.upstream().is_empty());
    assert_eq!(task.navigation(), None);

    let send = TestCmd::send(SharedMsg::A);
    assert_eq!(send.task_units(), 0);
    assert_eq!(send.upstream(), &[Upstream::Shared(SharedMsg::A)]);
    assert_eq!(send.navigation(), None);

    assert_eq!(
        TestCmd::navigate(Route::Home).navigation(),
        Some(&Nav::Push(Route::Home))
    );
    assert_eq!(
        TestCmd::push(Route::Home).navigation(),
        Some(&Nav::Push(Route::Home))
    );
    assert_eq!(
        TestCmd::replace(Route::Login).navigation(),
        Some(&Nav::Replace(Route::Login))
    );
    assert_eq!(TestCmd::back().navigation(), Some(&Nav::Back));
    assert_eq!(TestCmd::forward().navigation(), Some(&Nav::Forward));
}

#[test]
fn builders_accumulate_effects() {
    let command = TestCmd::task(Task::done(Msg(1)))
        .with_task(Task::done(Msg(2)))
        .with_upstream(Upstream::Layout(LayoutMsg::Banner))
        .with_upstream(Upstream::Shared(SharedMsg::B));

    assert_eq!(command.task_units(), 2);
    assert_eq!(
        command.upstream(),
        &[
            Upstream::Layout(LayoutMsg::Banner),
            Upstream::Shared(SharedMsg::B),
        ]
    );
    let (task, _, _) = command.into_parts();
    let mut messages = collect_task(task);
    messages.sort_by_key(|message| message.0);
    assert_eq!(messages, [Msg(1), Msg(2)]);
}

#[test]
fn try_batch_merges_channels_and_coalesces_identical_intents() {
    let command = TestCmd::try_batch([
        TestCmd::push(Route::Home).with_task(Task::done(Msg(1))),
        TestCmd::send(SharedMsg::A),
        TestCmd::push(Route::Home),
        TestCmd::send(SharedMsg::B),
    ])
    .unwrap();

    assert_eq!(command.navigation(), Some(&Nav::Push(Route::Home)));
    assert_eq!(
        command.upstream(),
        &[
            Upstream::Shared(SharedMsg::A),
            Upstream::Shared(SharedMsg::B)
        ]
    );
    assert_eq!(command.task_units(), 1);
}

#[test]
fn try_batch_reports_both_conflicting_intents() {
    let conflict = match TestCmd::try_batch([
        TestCmd::push(Route::Home),
        TestCmd::push(Route::Login),
        TestCmd::replace(Route::Settings),
    ]) {
        Ok(_) => panic!("expected a navigation conflict"),
        Err(conflict) => conflict,
    };

    assert_eq!(conflict.first(), &Nav::Push(Route::Home));
    assert_eq!(conflict.second(), &Nav::Push(Route::Login));
    let (first, second) = conflict.into_parts();
    assert_eq!(first, Nav::Push(Route::Home));
    assert_eq!(second, Nav::Push(Route::Login));
}

#[test]
fn push_and_replace_of_the_same_route_disagree() {
    let conflict =
        match TestCmd::try_batch([TestCmd::push(Route::Home), TestCmd::replace(Route::Home)]) {
            Ok(_) => panic!("expected a navigation conflict"),
            Err(conflict) => conflict,
        };
    assert_eq!(conflict.first(), &Nav::Push(Route::Home));
    assert_eq!(conflict.second(), &Nav::Replace(Route::Home));
}

#[test]
fn try_batch_accepts_empty_input() {
    let command = TestCmd::try_batch([]).unwrap();
    assert_eq!(command.task_units(), 0);
    assert!(command.upstream().is_empty());
    assert_eq!(command.navigation(), None);
}

#[cfg(debug_assertions)]
#[test]
fn batch_panics_on_conflict_in_debug_builds() {
    let result = catch_unwind(AssertUnwindSafe(|| {
        TestCmd::batch([TestCmd::push(Route::Home), TestCmd::replace(Route::Login)])
    }));
    let payload = match result {
        Ok(_) => panic!("expected a debug panic from Cmd::batch"),
        Err(payload) => payload,
    };
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap();
    assert!(
        message.contains("conflicting navigation intents"),
        "{message}"
    );
    assert!(message.contains("Push"), "{message}");
    assert!(message.contains("Replace"), "{message}");
}

#[cfg(not(debug_assertions))]
#[test]
fn batch_keeps_first_intent_in_release_builds_and_merges_other_channels() {
    let command = TestCmd::batch([
        TestCmd::push(Route::Home).with_task(Task::done(Msg(7))),
        TestCmd::replace(Route::Login),
        TestCmd::send(SharedMsg::A),
    ]);
    assert_eq!(command.navigation(), Some(&Nav::Push(Route::Home)));
    assert_eq!(command.upstream(), &[Upstream::Shared(SharedMsg::A)]);
    assert_eq!(collect_task(command.into_parts().0), [Msg(7)]);
}

#[test]
fn batch_merges_other_channels_and_coalesces_same_intent() {
    let command = TestCmd::batch([
        TestCmd::push(Route::Home).with_task(Task::done(Msg(7))),
        TestCmd::send(SharedMsg::A),
        TestCmd::push(Route::Home),
    ]);
    assert_eq!(command.navigation(), Some(&Nav::Push(Route::Home)));
    assert_eq!(command.upstream(), &[Upstream::Shared(SharedMsg::A)]);
    assert_eq!(collect_task(command.into_parts().0), [Msg(7)]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RootRoute(&'static str);

#[derive(Clone, Debug, PartialEq, Eq)]
enum RootUpstream {
    Lifted(Upstream),
}

impl UpstreamTarget for RootUpstream {
    fn target_rank(&self) -> u32 {
        match self {
            Self::Lifted(inner) => inner.target_rank(),
        }
    }

    fn target_name(&self) -> &'static str {
        match self {
            Self::Lifted(inner) => inner.target_name(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RootMsg(u32);

impl OwnerMessage for RootMsg {
    type Upstream = RootUpstream;
    type Route = RootRoute;
}

#[test]
fn map_owner_lifts_every_channel() {
    let command = TestCmd::push(Route::Home)
        .with_task(Task::done(Msg(7)))
        .with_upstream(Upstream::Shared(SharedMsg::A));

    let mapped: Cmd<RootMsg> = command.map_owner(
        |message| RootMsg(message.0 + 1),
        RootUpstream::Lifted,
        |navigation| {
            navigation.map(|route| match route {
                Route::Home => RootRoute("home"),
                Route::Login => RootRoute("login"),
                Route::Settings => RootRoute("settings"),
            })
        },
    );

    assert_eq!(mapped.navigation(), Some(&Nav::Push(RootRoute("home"))));
    assert_eq!(
        mapped.upstream(),
        &[RootUpstream::Lifted(Upstream::Shared(SharedMsg::A))]
    );
    assert_eq!(collect_task(mapped.into_parts().0), [RootMsg(8)]);
}
