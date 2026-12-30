//! Sundae's application facade.
//!
//! Applications normally depend on this crate only. It re-exports the logical
//! application model from `sundae-core`, the shared path rules from
//! `sundae-routing`, the procedural macros from `sundae-macros`, and the iced
//! widget module used to build views.

#![forbid(unsafe_code)]

// Lets generated code use `::sundae::...` even inside this crate itself.
extern crate self as sundae;

pub use iced_widget::core::{
    Alignment, Background, Border, Color, ContentFit, Length, Padding, Pixels, Shadow, alignment,
    border,
};
pub use sundae_core::*;
pub use sundae_macros::{asset, routes};
pub use sundae_routing::{
    InsertError, MatchError, Param, PathError, PathTail, PathTailError, Pattern, Probe, RawMatch,
    ReverseError, Router, Segment, Target, normalize_path, split_target,
};

/// Re-exported iced widgets for building views.
///
/// Sundae adds no widget layer of its own: views use ordinary iced widgets,
/// whether through this module or a direct `iced` dependency.
pub mod widget {
    pub use iced_widget::*;
}

/// The element type produced by Sundae views: an ordinary iced element with
/// iced's default theme and renderer.
pub type Element<'a, Message, Renderer = iced_widget::Renderer> =
    iced_widget::core::Element<'a, Message, iced_widget::Theme, Renderer>;

/// An owned element with no borrow lifetime.
///
/// Views return this by default so they do not need lifetime parameters.
/// Borrowed [`Element`] values remain available when a view deliberately
/// borrows state or shared data for one render.
pub type View<Message, Renderer = iced_widget::Renderer> = Element<'static, Message, Renderer>;

/// Conversion accepted for the output of generated page and layout `view` calls.
///
/// This exists so a wrong `view` return type produces a targeted diagnostic
/// instead of an obscure iterator error. Application code normally returns a
/// [`View`] or borrowed [`Element`] directly and never names this trait.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a valid `view` output for a page or layout",
    note = "`view` should return `sundae::View<Message>` (owned, no lifetime annotations) or borrowed `sundae::Element<'_, Message>`; build elements from iced widgets (for example `sundae::widget::text`) and finish with `.into()`"
)]
pub trait ViewOutput<Message> {
    /// Reborrow this output as an element with any shorter lifetime.
    fn into_view_output<'a>(self) -> Element<'a, Message>
    where
        Self: 'a;
}

impl<'view, Message> ViewOutput<Message> for Element<'view, Message> {
    fn into_view_output<'out>(self) -> Element<'out, Message>
    where
        Self: 'out,
    {
        self
    }
}

/// Implementation details referenced by macro expansions.
///
/// This module is not part of the public API and may change with any Sundae
/// release.
#[doc(hidden)]
pub mod __private {
    pub use crate::__sundae_app_wrapper;
    pub use sundae_core::{
        AppContext, AppMessageParts, AppRoute, AppSpec, Capture, DomainContext, InstanceKey,
        NodeId, RootDispatch, RouteChain, RouteTable, Runtime, UpstreamParts, parse_capture,
    };
    pub use sundae_routing::{MatchError, PathTail, Pattern, Router};
}

/// Implement the public generated `App` wrapper over a core [`Runtime`].
///
/// This macro is an implementation detail referenced by `routes!`; generated
/// applications use the emitted wrapper methods and trait implementations.
#[doc(hidden)]
#[macro_export]
macro_rules! __sundae_app_wrapper {
    ($app:ident, $spec:ident) => {
        /// The generated headless application runtime for this route table.
        pub struct $app {
            inner: $crate::__private::Runtime<$spec>,
        }

        impl $app {
            /// Create an empty app with the route router and shared state.
            pub fn new(
                shared: <$spec as $crate::__private::AppSpec>::Shared,
            ) -> Self {
                Self {
                    inner: $crate::__private::Runtime::new(shared),
                }
            }

            /// The current typed route, if a page is mounted.
            pub fn route(&self) -> ::core::option::Option<&<$spec as $crate::__private::AppSpec>::Route> {
                self.inner.route()
            }

            /// The active page instance id, if any.
            pub fn page_id(&self) -> ::core::option::Option<$crate::InstanceId> {
                self.inner.page_id()
            }

            /// Active layout instance ids from outermost to innermost.
            pub fn layout_ids(&self) -> ::std::vec::Vec<$crate::InstanceId> {
                self.inner.layout_ids()
            }

            /// The redirect chain of the last navigation that exceeded the guard limit.
            pub fn guard_loop(
                &self,
            ) -> ::core::option::Option<&[<$spec as $crate::__private::AppSpec>::Route]> {
                self.inner.guard_loop()
            }

            /// Drain tasks produced by page/layout `init` during navigation.
            pub fn take_pending_tasks(
                &mut self,
            ) -> $crate::Task<<$spec as $crate::__private::AppSpec>::Message> {
                self.inner.take_pending_tasks()
            }

            /// The current resolved location including preserved query and fragment.
            pub fn location(&self) -> ::core::option::Option<::std::string::String> {
                self.inner.location()
            }

            /// The history operation resolved by the last update, not yet flushed.
            pub fn pending_history_action(
                &self,
            ) -> ::core::option::Option<&$crate::HistoryAction> {
                self.inner.pending_history_action()
            }

            /// Take the history operation resolved by the last update, if any.
            pub fn take_history_action(
                &mut self,
            ) -> ::core::option::Option<$crate::HistoryAction> {
                self.inner.take_history_action()
            }

            /// Apply any pending resolved history operation to `driver`.
            pub fn flush_history(&mut self, driver: &mut impl $crate::Driver) {
                self.inner.flush_history(driver);
            }

            /// Resolve a location path (with optional query/fragment), guards, and mount state.
            pub fn visit(
                &mut self,
                target: &str,
            ) -> ::core::result::Result<(), $crate::MatchError> {
                self.inner.visit(target)
            }

            /// Resolve an external history event location.
            pub fn handle_history_event(&mut self, event: &$crate::HistoryEvent) {
                self.inner.handle_history_event(event);
            }

            /// Activate a link target through guards and update the driver.
            pub fn navigate(
                &mut self,
                driver: &mut impl $crate::Driver,
                target: &str,
            ) -> ::core::result::Result<(), $crate::MatchError> {
                self.inner.navigate(driver, target)
            }

            /// Run one complete turn for a root message or addressed task result.
            pub fn update(
                &mut self,
                message: impl ::core::convert::Into<
                    <$spec as $crate::__private::AppSpec>::Message,
                >,
            ) -> ::core::result::Result<
                $crate::TurnEffects<<$spec as $crate::__private::AppSpec>::Message>,
                $crate::WaveLimitExceeded,
            > {
                self.inner.update(message)
            }

            /// Run one complete turn and immediately apply history to `driver`.
            pub fn update_with_driver(
                &mut self,
                driver: &mut impl $crate::Driver,
                message: impl ::core::convert::Into<
                    <$spec as $crate::__private::AppSpec>::Message,
                >,
            ) -> ::core::result::Result<
                $crate::TurnEffects<<$spec as $crate::__private::AppSpec>::Message>,
                $crate::WaveLimitExceeded,
            > {
                self.inner.update_with_driver(driver, message)
            }

            /// Render the active page and layout chain.
            pub fn view(
                &self,
            ) -> ::core::option::Option<<$spec as $crate::__private::AppSpec>::View<'_>> {
                self.inner.view()
            }
        }

        impl ::core::ops::Deref for $app {
            type Target = $crate::__private::Runtime<$spec>;

            fn deref(&self) -> &Self::Target {
                &self.inner
            }
        }

        impl ::core::ops::DerefMut for $app {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.inner
            }
        }

        impl $crate::HasShared for $app {
            type Shared = <$spec as $crate::__private::AppSpec>::Shared;

            fn shared(&self) -> &Self::Shared {
                <$crate::__private::Runtime<$spec> as $crate::HasShared>::shared(&self.inner)
            }
        }

        impl $crate::HasCaptures for $app {
            fn capture_values(&self) -> &[::std::string::String] {
                <$crate::__private::Runtime<$spec> as $crate::HasCaptures>::capture_values(
                    &self.inner,
                )
            }
        }

        impl $crate::HasQuery for $app {
            fn query_string(&self) -> &str {
                <$crate::__private::Runtime<$spec> as $crate::HasQuery>::query_string(&self.inner)
            }
        }

        impl $crate::HasPathTail for $app {
            fn path_tail(&self) -> &$crate::PathTail {
                <$crate::__private::Runtime<$spec> as $crate::HasPathTail>::path_tail(
                    &self.inner,
                )
            }
        }

        impl $crate::HasRouteInfo for $app {
            fn route_info(&self) -> $crate::RouteInfo<'_> {
                <$crate::__private::Runtime<$spec> as $crate::HasRouteInfo>::route_info(
                    &self.inner,
                )
            }
        }

        impl $crate::RuntimeApp for $app {
            type Route = <$spec as $crate::__private::AppSpec>::Route;
            type Message = <$spec as $crate::__private::AppSpec>::Message;

            fn owner_chain(&self) -> ::std::vec::Vec<::std::string::String> {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::owner_chain(
                    &self.inner,
                )
            }

            fn owner_of(&self, message: &Self::Message) -> &'static str {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::owner_of(
                    &self.inner,
                    message,
                )
            }

            fn update(&mut self, message: Self::Message) -> $crate::Cmd<Self::Message> {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::update(
                    &mut self.inner,
                    message,
                )
            }

            fn deliver_upstream(
                &mut self,
                upstream: <Self::Message as $crate::OwnerMessage>::Upstream,
            ) -> $crate::Cmd<Self::Message> {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::deliver_upstream(
                    &mut self.inner,
                    upstream,
                )
            }

            fn subscriptions(&self) -> $crate::Subscription<Self::Message> {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::subscriptions(
                    &self.inner,
                )
            }

            fn resolve_navigation(
                &mut self,
                navigation: $crate::Nav<Self::Route>,
            ) -> ::core::option::Option<$crate::HistoryAction> {
                <$crate::__private::Runtime<$spec> as $crate::RuntimeApp>::resolve_navigation(
                    &mut self.inner,
                    navigation,
                )
            }
        }

        impl $crate::HostedApp for $app {
            type View<'a>
                = <$spec as $crate::__private::AppSpec>::View<'a>
            where
                Self: 'a;

            fn create() -> Self {
                Self::new(
                    <<$spec as $crate::__private::AppSpec>::Shared as ::core::default::Default>::default(),
                )
            }

            fn visit(&mut self, location: &str) {
                let _ = $crate::__private::Runtime::visit(&mut self.inner, location);
            }

            fn location(&self) -> ::core::option::Option<::std::string::String> {
                $crate::__private::Runtime::location(&self.inner)
            }

            fn take_pending_tasks(
                &mut self,
            ) -> $crate::Task<<$spec as $crate::__private::AppSpec>::Message> {
                $crate::__private::Runtime::take_pending_tasks(&mut self.inner)
            }

            fn handle_history_event(&mut self, event: &$crate::HistoryEvent) {
                $crate::__private::Runtime::handle_history_event(&mut self.inner, event);
            }

            fn update_with_effects(
                &mut self,
                message: <$spec as $crate::__private::AppSpec>::Message,
            ) -> ::core::result::Result<
                $crate::TurnEffects<<$spec as $crate::__private::AppSpec>::Message>,
                $crate::WaveLimitExceeded,
            > {
                $crate::__private::Runtime::update(&mut self.inner, message)
            }

            fn flush_history(&mut self, driver: &mut impl $crate::Driver) {
                $crate::__private::Runtime::flush_history(&mut self.inner, driver);
            }

            fn view(
                &self,
            ) -> ::core::option::Option<
                <$spec as $crate::__private::AppSpec>::View<'_>,
            > {
                $crate::__private::Runtime::view(&self.inner)
            }
        }
    };
}
