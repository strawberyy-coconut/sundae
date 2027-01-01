//! Read-only extractor inputs for guards, layouts, and pages.
//!
//! Lifecycle functions declare only the inputs they use as extractor
//! parameters. Extraction borrows the active application context for the
//! duration of one call and never yields an owned handle to another owner's
//! state.

use std::fmt;
use std::marker::PhantomData;

use iced_futures::MaybeSend;
use serde::de::DeserializeOwned;
use sundae_routing::{PathTail, split_target};

use crate::capture::decode_captures;
use crate::{Cmd, UpstreamFromLayout};

/// A read-only input extracted from an application context for one call.
///
/// The lifetime `'a` is the borrow of the context supplied to the call. Views
/// such as `session::View<'a>` and layout handles such as
/// `Scope<'a, SomeLayout>` borrow from that context for exactly one call.
pub trait Extractor<'a, C>: Sized {
    /// Extract this input from `context`.
    fn extract(context: &'a C) -> Self;
}

/// A lifetime-aware projection from a shared or component source.
///
/// State modules implement this once for their borrowed view types; the
/// blanket [`Extractor`] implementation below then makes the view an
/// extractor wherever the context exposes its `Source`. The projection is
/// borrowed for one call; it is never cloned into persistent state.
pub trait FromRef<'a>: Sized {
    /// The shared source type this view projects from.
    type Source;

    /// Build the borrowed view from `source`.
    fn from_ref(source: &'a Self::Source) -> Self;
}

impl<'a, C, V> Extractor<'a, C> for V
where
    C: HasShared,
    V: FromRef<'a, Source = C::Shared>,
{
    fn extract(context: &'a C) -> Self {
        Self::from_ref(context.shared())
    }
}

/// A context that exposes the app's composed shared state.
pub trait HasShared {
    /// The app-defined shared state struct.
    type Shared;

    /// Borrow the shared state.
    fn shared(&self) -> &Self::Shared;
}

/// A context that exposes the matched route's ordered capture values.
pub trait HasCaptures {
    /// Raw capture values in path declaration order.
    fn capture_values(&self) -> &[String];
}

/// A context that exposes the matched route's query string.
pub trait HasQuery {
    /// The raw query string without `?`, or an empty string when absent.
    fn query_string(&self) -> &str;
}

/// A context that exposes the active path's trailing wildcard.
pub trait HasPathTail {
    /// The validated wildcard tail of the matched route.
    fn path_tail(&self) -> &PathTail;
}

/// A context that exposes target metadata for the current location.
pub trait HasRouteInfo {
    /// Path, query, and fragment metadata for the current location.
    fn route_info(&self) -> RouteInfo<'_>;
}

/// The typed captures of the matched path.
///
/// For a path with one capture, `Path<T>` decodes that capture directly as
/// `T`. For a path with several captures, `T` is decoded from the captures as
/// an ordered sequence in path-declaration order, such as a tuple of capture
/// types or a struct deriving `Deserialize`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Path<T>(pub T);

impl<T> Path<T> {
    /// Consume the wrapper and return the typed captures.
    pub fn into_inner(self) -> T {
        self.0
    }

    /// Borrow the typed captures.
    pub fn get(&self) -> &T {
        &self.0
    }
}

impl<'a, C: HasCaptures, T: DeserializeOwned> Extractor<'a, C> for Path<T> {
    fn extract(context: &'a C) -> Self {
        Path(
            decode_captures(context.capture_values())
                .expect("matched route captures were validated before extraction"),
        )
    }
}

impl<'a, C: HasPathTail> Extractor<'a, C> for PathTail {
    fn extract(context: &'a C) -> Self {
        context.path_tail().clone()
    }
}

/// A failure parsing the query string into its declared type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryError {
    /// A readable parse failure.
    pub message: String,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for QueryError {}

/// The typed query string extractor.
///
/// Query parsing is ordinary page data: a parse failure is stored in the
/// inner `Result` rather than turning the navigation into not-found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query<T>(pub Result<T, QueryError>);

impl<T> Query<T> {
    /// Consume the wrapper and return the parse result.
    pub fn into_result(self) -> Result<T, QueryError> {
        self.0
    }

    /// Borrow the parse result.
    pub fn as_ref(&self) -> Result<&T, &QueryError> {
        self.0.as_ref()
    }

    /// The parsed value, if parsing succeeded.
    pub fn ok(self) -> Option<T> {
        self.0.ok()
    }
}

impl<T> From<Query<T>> for Result<T, QueryError> {
    fn from(query: Query<T>) -> Self {
        query.0
    }
}

impl<'a, C: HasQuery, T: DeserializeOwned> Extractor<'a, C> for Query<T> {
    fn extract(context: &'a C) -> Self {
        Query(
            serde_urlencoded::from_str::<T>(context.query_string()).map_err(|error| QueryError {
                message: error.to_string(),
            }),
        )
    }
}

/// Path, query, and fragment metadata for the current location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteInfo<'a> {
    /// The location path, including any captures.
    pub path: &'a str,
    /// The raw query string without the leading `?`.
    pub query: Option<&'a str>,
    /// The raw fragment without the leading `#`.
    pub fragment: Option<&'a str>,
}

impl<'a> RouteInfo<'a> {
    /// Split a target string into route metadata.
    pub fn from_target(target: &'a str) -> Self {
        let target = split_target(target);
        Self {
            path: target.path,
            query: target.query,
            fragment: target.fragment,
        }
    }

    /// Rebuild the full canonical location string: path, optional `?query`,
    /// and optional `#fragment`.
    ///
    /// Guards use this to carry the attempted location into a redirect target,
    /// for example as a `next` query parameter on the login route.
    pub fn location(&self) -> String {
        let mut location = self.path.to_owned();
        if let Some(query) = self.query
            && !query.is_empty()
        {
            location.push('?');
            location.push_str(query);
        }
        if let Some(fragment) = self.fragment {
            location.push('#');
            location.push_str(fragment);
        }
        location
    }
}

impl<'a, C: HasRouteInfo> Extractor<'a, C> for RouteInfo<'a> {
    fn extract(context: &'a C) -> Self {
        context.route_info()
    }
}

/// A layout module's state type exposed to descendants through [`Scope`].
///
/// The route macro generates the implementation for each layout state type,
/// linking it to its message type and read-only view projection.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be used as a layout in `routes!` because it does not implement `LayoutOwner`",
    note = "implement `LayoutOwner` for the layout type with `type Message = ...;`, `type View<'a> = ...;`, and `fn view(state: &Self) -> Self::View<'_>`"
)]
pub trait LayoutOwner: 'static {
    /// The layout's own message type.
    type Message: MaybeSend + 'static;

    /// The read-only projection exposed to descendants and guards.
    type View<'a>;

    /// Borrow a read-only view of the layout state.
    fn view<'a>(state: &'a Self) -> Self::View<'a>;
}

/// A context that holds a mounted layout state type.
pub trait HasLayout<L: LayoutOwner> {
    /// Borrow the layout state.
    fn layout(&self) -> &L;
}

/// A borrowed handle to a mounted ancestor layout.
///
/// Descendants use [`Scope::view`] to read the layout's deliberate read-only
/// projection and [`Scope::send`] to build a typed message command to that
/// layout. No mutable handle to the layout is ever handed out.
pub struct Scope<'a, L: LayoutOwner> {
    state: &'a L,
    marker: PhantomData<fn() -> L>,
}

impl<L: LayoutOwner> Clone for Scope<'_, L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L: LayoutOwner> Copy for Scope<'_, L> {}

impl<'a, L: LayoutOwner> Scope<'a, L> {
    /// Create a scope handle over a borrowed layout state.
    pub fn new(state: &'a L) -> Self {
        Self {
            state,
            marker: PhantomData,
        }
    }

    /// Borrow the layout's read-only descendant view.
    pub fn view(&self) -> L::View<'a> {
        L::view(self.state)
    }

    /// Build a command sending a typed message to this layout.
    ///
    /// The destination owner is encoded in the command's upstream enum, so
    /// this only compiles when the app's upstream type addresses this layout.
    pub fn send<M: 'static, U, R>(&self, message: L::Message) -> Cmd<M, U, R>
    where
        U: UpstreamFromLayout<L>,
    {
        Cmd::none().with_upstream(U::from_layout(message))
    }
}

impl<'a, C: HasLayout<L>, L: LayoutOwner> Extractor<'a, C> for Scope<'a, L> {
    fn extract(context: &'a C) -> Self {
        Self::new(context.layout())
    }
}
