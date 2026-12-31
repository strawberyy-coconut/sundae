//! Function adapters that turn extractor parameters into lifecycle calls.
//!
//! A guard, init, update, or view function declares only the read-only inputs
//! it needs. Each adapter collects those extractor types in an `Args` tuple so
//! Rust can infer them for named functions with higher-ranked lifetimes.

use iced_futures::Subscription;

use crate::{Cmd, Extractor, Guard};

/// Adapter for a guard function returning [`Guard`].
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid guard function for `routes!`",
    note = "a guard takes only extractor parameters (for example a root-state `View` or `Path<T>`) and returns `sundae::Guard<Route>`"
)]
pub trait GuardHandler<'a, C, Args, R> {
    /// Extract the guard's inputs and evaluate it.
    fn call(&self, context: &'a C) -> Guard<R>;
}

macro_rules! impl_guard_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, R, $($extractor),*> GuardHandler<'a, C, ($($extractor,)*), R> for F
        where
            $($extractor: Extractor<'a, C>,)*
            F: Fn($($extractor),*) -> Guard<R>,
        {
            fn call(&self, _context: &'a C) -> Guard<R> {
                self($($extractor::extract(_context)),*)
            }
        }
    };
}

impl_guard_handler!();
impl_guard_handler!(A0);
impl_guard_handler!(A0, A1);
impl_guard_handler!(A0, A1, A2);
impl_guard_handler!(A0, A1, A2, A3);
impl_guard_handler!(A0, A1, A2, A3, A4);
impl_guard_handler!(A0, A1, A2, A3, A4, A5);

/// Adapter for a page or layout `init` function.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `init` function for a page or layout",
    note = "`init` takes only extractor parameters (for example `Path<T>`, `Query<T>`, `Scope<L>`, or a root-state `View`) and returns `(State, Cmd<Message>)`"
)]
pub trait InitHandler<'a, C, Args, U, R> {
    /// The owner state type produced by `init`.
    type State;
    /// The owner message type carried by the returned command.
    type Message;

    /// Extract inputs and run `init`.
    fn call(&self, context: &'a C) -> (Self::State, Cmd<Self::Message, U, R>);
}

macro_rules! impl_init_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, S, M, U, R, $($extractor),*> InitHandler<'a, C, (S, M, $($extractor,)*), U, R> for F
        where
            $($extractor: Extractor<'a, C>,)*
            F: Fn($($extractor),*) -> (S, Cmd<M, U, R>),
        {
            type State = S;
            type Message = M;

            fn call(&self, _context: &'a C) -> (S, Cmd<M, U, R>) {
                self($($extractor::extract(_context)),*)
            }
        }
    };
}

impl_init_handler!();
impl_init_handler!(A0);
impl_init_handler!(A0, A1);
impl_init_handler!(A0, A1, A2);
impl_init_handler!(A0, A1, A2, A3);
impl_init_handler!(A0, A1, A2, A3, A4);
impl_init_handler!(A0, A1, A2, A3, A4, A5);

/// Adapter for a page or layout `update` function.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `update` function for a page or layout",
    note = "`update` takes `(&mut State, Message, <extractors...>)` and returns `Cmd<Message>`; return `Cmd::none()` when there are no effects"
)]
pub trait UpdateHandler<'a, C, Args, U, R> {
    /// The owner state type passed mutably to `update`.
    type State;
    /// The owner message type.
    type Message;

    /// Extract inputs and run `update` over `state`.
    fn call(
        &self,
        state: &mut Self::State,
        message: Self::Message,
        context: &'a C,
    ) -> Cmd<Self::Message, U, R>;
}

macro_rules! impl_update_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, S, M, U, R, $($extractor),*> UpdateHandler<'a, C, (S, M, $($extractor,)*), U, R> for F
        where
            $($extractor: Extractor<'a, C>,)*
            F: Fn(&mut S, M, $($extractor),*) -> Cmd<M, U, R>,
        {
            type State = S;
            type Message = M;

            fn call(&self, state: &mut S, message: M, _context: &'a C) -> Cmd<M, U, R> {
                self(state, message, $($extractor::extract(_context)),*)
            }
        }
    };
}

impl_update_handler!();
impl_update_handler!(A0);
impl_update_handler!(A0, A1);
impl_update_handler!(A0, A1, A2);
impl_update_handler!(A0, A1, A2, A3);
impl_update_handler!(A0, A1, A2, A3, A4);
impl_update_handler!(A0, A1, A2, A3, A4, A5);

/// Adapter for a page or layout `view` function.
///
/// The output type is inferred from the function's return type. Ordinary
/// views return an owned `sundae::View<Message>`; returning a borrowed
/// `Element<'_, Message>` to borrow state for one render remains supported.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `view` function for a page or layout",
    note = "`view` takes `(&State, <extractors...>)` and returns owned `sundae::View<Message>` by default (borrowed `Element<'_, Message>` is also accepted)"
)]
pub trait ViewHandler<'a, C, Args> {
    /// The owner state type passed read-only to `view`.
    type State;
    /// The rendered output, which may borrow the state.
    type Output;

    /// Extract inputs and run `view`.
    fn call(&self, state: &'a Self::State, context: &'a C) -> Self::Output;
}

macro_rules! impl_view_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, S, O, $($extractor),*> ViewHandler<'a, C, (S, O, $($extractor,)*)> for F
        where
            S: 'a,
            $($extractor: Extractor<'a, C>,)*
            F: Fn(&'a S, $($extractor),*) -> O,
        {
            type State = S;
            type Output = O;

            fn call(&self, state: &'a S, _context: &'a C) -> O {
                self(state, $($extractor::extract(_context)),*)
            }
        }
    };
}

impl_view_handler!();
impl_view_handler!(A0);
impl_view_handler!(A0, A1);
impl_view_handler!(A0, A1, A2);
impl_view_handler!(A0, A1, A2, A3);
impl_view_handler!(A0, A1, A2, A3, A4);
impl_view_handler!(A0, A1, A2, A3, A4, A5);

/// Adapter for a page or layout `subscriptions` function.
///
/// Subscriptions receive read-only inputs through the same extractor
/// mechanism as `view` and return the owner's message stream.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `subscriptions` function for a page or layout",
    note = "`subscriptions` takes `(&State, <extractors...>)` and returns `Subscription<Message>`; return `Subscription::none()` when unused"
)]
pub trait SubscriptionHandler<'a, C, Args> {
    /// The owner state type passed read-only to `subscriptions`.
    type State;
    /// The owner message type emitted by the subscription.
    type Message: 'static;

    /// Extract inputs and build the subscription.
    fn call(&self, state: &'a Self::State, context: &'a C) -> Subscription<Self::Message>;
}

macro_rules! impl_subscription_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, S, M, $($extractor),*> SubscriptionHandler<'a, C, (S, M, $($extractor,)*)> for F
        where
            S: 'a,
            M: 'static,
            $($extractor: Extractor<'a, C>,)*
            F: Fn(&'a S, $($extractor),*) -> Subscription<M>,
        {
            type State = S;
            type Message = M;

            fn call(&self, state: &'a S, _context: &'a C) -> Subscription<M> {
                self(state, $($extractor::extract(_context)),*)
            }
        }
    };
}

impl_subscription_handler!();
impl_subscription_handler!(A0);
impl_subscription_handler!(A0, A1);
impl_subscription_handler!(A0, A1, A2);
impl_subscription_handler!(A0, A1, A2, A3);
impl_subscription_handler!(A0, A1, A2, A3, A4);
impl_subscription_handler!(A0, A1, A2, A3, A4, A5);

/// Adapter for a layout `view` function that receives an outlet element.
///
/// The layout view declares its state, any read-only extractor inputs, and the
/// outlet element as its final parameter. The output type is inferred from the
/// function's return type, allowing the generated glue to supply the generated
/// node message type without naming it in the layout module.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid layout `view` function",
    note = "layout `view` takes `(&State, <extractors...>, outlet)` and returns an element; the default owned form is `View<M>` with `M: From<layout::Message> + Clone + 'static`"
)]
pub trait OutletViewHandler<'a, C, Outlet, Args> {
    /// The layout state type passed read-only to `view`.
    type State;
    /// The rendered output, which may borrow the state and context.
    type Output;

    /// Extract inputs and run `view` with `outlet`.
    fn call(&self, state: &'a Self::State, outlet: Outlet, context: &'a C) -> Self::Output;
}

macro_rules! impl_outlet_view_handler {
    ($($extractor:ident),*) => {
        impl<'a, C, F, S, O, Q, $($extractor),*> OutletViewHandler<'a, C, Q, (S, O, Q, $($extractor,)*)> for F
        where
            S: 'a,
            $($extractor: Extractor<'a, C>,)*
            F: Fn(&'a S $(, $extractor)*, Q) -> O,
        {
            type State = S;
            type Output = O;

            fn call(&self, state: &'a S, outlet: Q, _context: &'a C) -> O {
                self(state $(, $extractor::extract(_context))*, outlet)
            }
        }
    };
}

impl_outlet_view_handler!();
impl_outlet_view_handler!(A0);
impl_outlet_view_handler!(A0, A1);
impl_outlet_view_handler!(A0, A1, A2);
impl_outlet_view_handler!(A0, A1, A2, A3);
impl_outlet_view_handler!(A0, A1, A2, A3, A4);
impl_outlet_view_handler!(A0, A1, A2, A3, A4, A5);

/// Extract a guard's inputs and evaluate it.
pub fn call_guard<'a, C, F, Args, R>(function: F, context: &'a C) -> Guard<R>
where
    F: GuardHandler<'a, C, Args, R>,
{
    function.call(context)
}

/// Extract a page or layout's init inputs and run it.
#[allow(clippy::type_complexity)]
pub fn call_init<'a, C, F, Args, U, R>(
    function: F,
    context: &'a C,
) -> (
    <F as InitHandler<'a, C, Args, U, R>>::State,
    Cmd<<F as InitHandler<'a, C, Args, U, R>>::Message, U, R>,
)
where
    F: InitHandler<'a, C, Args, U, R>,
{
    function.call(context)
}

/// Extract an owner's update inputs and run update over `state`.
pub fn call_update<'a, C, F, Args, U, R>(
    function: F,
    state: &mut <F as UpdateHandler<'a, C, Args, U, R>>::State,
    message: <F as UpdateHandler<'a, C, Args, U, R>>::Message,
    context: &'a C,
) -> Cmd<<F as UpdateHandler<'a, C, Args, U, R>>::Message, U, R>
where
    F: UpdateHandler<'a, C, Args, U, R>,
{
    function.call(state, message, context)
}

/// Extract an owner's view inputs and render it.
pub fn call_view<'a, C, F, Args>(
    function: F,
    state: &'a <F as ViewHandler<'a, C, Args>>::State,
    context: &'a C,
) -> <F as ViewHandler<'a, C, Args>>::Output
where
    F: ViewHandler<'a, C, Args>,
{
    function.call(state, context)
}

/// Extract a layout view's inputs and render it around `outlet`.
pub fn call_outlet_view<'a, C, F, Outlet, Args>(
    function: F,
    state: &'a <F as OutletViewHandler<'a, C, Outlet, Args>>::State,
    outlet: Outlet,
    context: &'a C,
) -> <F as OutletViewHandler<'a, C, Outlet, Args>>::Output
where
    F: OutletViewHandler<'a, C, Outlet, Args>,
{
    function.call(state, outlet, context)
}

/// Extract a page or layout's subscription inputs and build its subscription.
pub fn call_subscriptions<'a, C, F, Args>(
    function: F,
    state: &'a <F as SubscriptionHandler<'a, C, Args>>::State,
    context: &'a C,
) -> Subscription<<F as SubscriptionHandler<'a, C, Args>>::Message>
where
    F: SubscriptionHandler<'a, C, Args>,
{
    function.call(state, context)
}
