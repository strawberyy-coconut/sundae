//! Owner lifecycle contracts implemented by the `#[sundae::page]` and
//! `#[sundae::layout]` attribute macros.
//!
//! The generated impls live in the owner's module. Each lifecycle helper trait
//! is implemented for the owner type with the extractor bounds its function
//! signatures require, so `routes!` only needs a trait bound to call an owner
//! and the compiler checks extractor availability against the app context.

use iced_futures::{MaybeSend, Subscription};

use crate::{Cmd, LayoutOwner};

/// The three effect types of a command, used by owner macros to recover the
/// app's upstream and route types from the generated `Cmd<M>` alias.
pub trait CommandEnv {
    /// Message channel type.
    type Message;
    /// Upstream message type.
    type Upstream;
    /// Navigation route type.
    type Route;
}

impl<M, U, R> CommandEnv for Cmd<M, U, R> {
    type Message = M;
    type Upstream = U;
    type Route = R;
}

/// A page owner mounted by a route table.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid page because it does not implement `Page`",
    note = "annotate an inherent `impl {Self}` block with `#[sundae::page]` containing `init`, `update`, `view`, and `subscriptions`"
)]
pub trait Page: Sized + 'static {
    /// The page message type.
    type Message: MaybeSend + 'static;
    /// The closed app upstream type carried by commands.
    type Upstream;
    /// The app route type carried by navigation intents.
    type Route;
}

/// Build a page through its generated `init` contract impl.
pub trait PageInit<'a, C>: Page {
    /// Run `init` with extractors taken from `ctx`.
    #[allow(clippy::type_complexity)]
    fn call_init(ctx: &'a C) -> (Self, Cmd<Self::Message, Self::Upstream, Self::Route>);
}

/// Advance a page through its generated `update` contract impl.
pub trait PageUpdate<'a, C>: Page {
    /// Run `update` with extractors taken from `ctx`.
    fn call_update(
        state: &mut Self,
        message: Self::Message,
        ctx: &'a C,
    ) -> Cmd<Self::Message, Self::Upstream, Self::Route>;
}

/// Render a page through its generated `view` contract impl.
pub trait PageView<'a, C>: Page {
    /// The rendered output element type.
    type Output;

    /// Run `view` with extractors taken from `ctx`.
    fn call_view(state: &'a Self, ctx: &'a C) -> Self::Output;
}

/// Build a page subscription through its generated `subscriptions` contract impl.
pub trait PageSubscriptions<'a, C>: Page {
    /// Run `subscriptions` with extractors taken from `ctx`.
    fn call_subscriptions(state: &'a Self, ctx: &'a C) -> Subscription<Self::Message>;
}

/// Build a page through its generated `init` contract impl.
#[allow(clippy::type_complexity)]
pub fn page_init<'a, P, C>(ctx: &'a C) -> (P, Cmd<P::Message, P::Upstream, P::Route>)
where
    P: Page + PageInit<'a, C>,
{
    <P as PageInit<'a, C>>::call_init(ctx)
}

/// Advance a page through its generated `update` contract impl.
pub fn page_update<'a, P, C>(
    state: &mut P,
    message: P::Message,
    ctx: &'a C,
) -> Cmd<P::Message, P::Upstream, P::Route>
where
    P: Page + PageUpdate<'a, C>,
{
    <P as PageUpdate<'a, C>>::call_update(state, message, ctx)
}

/// Render a page through its generated `view` contract impl.
pub fn page_view<'a, P, C>(state: &'a P, ctx: &'a C) -> <P as PageView<'a, C>>::Output
where
    P: Page + PageView<'a, C>,
{
    <P as PageView<'a, C>>::call_view(state, ctx)
}

/// Build a page subscription through its generated `subscriptions` contract impl.
pub fn page_subscriptions<'a, P, C>(state: &'a P, ctx: &'a C) -> Subscription<P::Message>
where
    P: Page + PageSubscriptions<'a, C>,
{
    <P as PageSubscriptions<'a, C>>::call_subscriptions(state, ctx)
}

/// A layout owner mounted by a route table.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid layout because it does not implement `Layout`",
    note = "implement `LayoutOwner` and annotate an inherent `impl {Self}` block with `#[sundae::layout]` containing `init`, `update`, `view`, and `subscriptions`"
)]
pub trait Layout: LayoutOwner + Sized {
    /// The closed app upstream type carried by commands.
    type Upstream;
    /// The app route type carried by navigation intents.
    type Route;
}

/// Build a layout through its generated `init` contract impl.
pub trait LayoutInit<'a, C>: Layout {
    /// Run `init` with extractors taken from `ctx`.
    #[allow(clippy::type_complexity)]
    fn call_init(
        ctx: &'a C,
    ) -> (
        Self,
        Cmd<<Self as LayoutOwner>::Message, Self::Upstream, Self::Route>,
    );
}

/// Advance a layout through its generated `update` contract impl.
pub trait LayoutUpdate<'a, C>: Layout {
    /// Run `update` with extractors taken from `ctx`.
    fn call_update(
        state: &mut Self,
        message: <Self as LayoutOwner>::Message,
        ctx: &'a C,
    ) -> Cmd<<Self as LayoutOwner>::Message, Self::Upstream, Self::Route>;
}

/// Render a layout through its generated `view` contract impl.
pub trait LayoutView<'a, C, Q>: Layout {
    /// The rendered output element type.
    type Output;

    /// Run `view` with extractors taken from `ctx` around `outlet`.
    fn call_view(state: &'a Self, ctx: &'a C, outlet: Q) -> Self::Output;
}

/// Build a layout subscription through its generated `subscriptions` contract impl.
pub trait LayoutSubscriptions<'a, C>: Layout {
    /// Run `subscriptions` with extractors taken from `ctx`.
    fn call_subscriptions(
        state: &'a Self,
        ctx: &'a C,
    ) -> Subscription<<Self as LayoutOwner>::Message>;
}

/// Build a layout through its generated `init` contract impl.
#[allow(clippy::type_complexity)]
pub fn layout_init<'a, P, C>(
    ctx: &'a C,
) -> (P, Cmd<<P as LayoutOwner>::Message, P::Upstream, P::Route>)
where
    P: Layout + LayoutInit<'a, C>,
{
    <P as LayoutInit<'a, C>>::call_init(ctx)
}

/// Advance a layout through its generated `update` contract impl.
pub fn layout_update<'a, P, C>(
    state: &mut P,
    message: <P as LayoutOwner>::Message,
    ctx: &'a C,
) -> Cmd<<P as LayoutOwner>::Message, P::Upstream, P::Route>
where
    P: Layout + LayoutUpdate<'a, C>,
{
    <P as LayoutUpdate<'a, C>>::call_update(state, message, ctx)
}

/// Render a layout through its generated `view` contract impl.
pub fn layout_view<'a, P, C, Q>(
    state: &'a P,
    outlet: Q,
    ctx: &'a C,
) -> <P as LayoutView<'a, C, Q>>::Output
where
    P: Layout + LayoutView<'a, C, Q>,
{
    <P as LayoutView<'a, C, Q>>::call_view(state, ctx, outlet)
}

/// Build a layout subscription through its generated `subscriptions` contract impl.
pub fn layout_subscriptions<'a, P, C>(
    state: &'a P,
    ctx: &'a C,
) -> Subscription<<P as LayoutOwner>::Message>
where
    P: Layout + LayoutSubscriptions<'a, C>,
{
    <P as LayoutSubscriptions<'a, C>>::call_subscriptions(state, ctx)
}
