use std::fmt;

use sundae_routing::{PathError, Pattern};

use crate::{Capture, InstanceKey, NodeId, RouteChain};

/// The kind of node in a pure route tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    /// The implicit root of a route table.
    Root,
    /// A path prefix that may group layouts and pages without creating a
    /// runtime instance.
    Scope(Pattern),
    /// A persistent runtime node that wraps all pages in its lexical block.
    Layout,
    /// A leaf page entry. Its pattern is relative to its enclosing scopes.
    Page(Pattern),
}

/// One node in a [`RouteTree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteNode {
    parent: Option<NodeId>,
    kind: NodeKind,
}

impl RouteNode {
    /// The parent node, or `None` for the root.
    pub fn parent(&self) -> Option<NodeId> {
        self.parent
    }

    /// What kind of route-table construct this node is.
    pub fn kind(&self) -> &NodeKind {
        &self.kind
    }
}

/// An error building or querying a pure route tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeError {
    /// A referenced node id does not exist in this tree.
    UnknownNode(NodeId),
    /// A page-only operation was called with a node that is not a page.
    NotAPage(NodeId),
    /// A child was added to a page, but pages are leaves.
    PageHasChildren(NodeId),
    /// A path pattern was invalid.
    Path(PathError),
    /// A capture name was introduced twice along one root-to-leaf path.
    DuplicateCapture(String),
    /// A capture required by the matched page was not supplied.
    MissingCapture(String),
    /// A supplied capture does not belong to the matched page.
    UnexpectedCapture(String),
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownNode(id) => write!(f, "unknown route-tree node {id}"),
            Self::NotAPage(id) => write!(f, "{id} is not a page"),
            Self::PageHasChildren(id) => write!(f, "page {id} cannot have children"),
            Self::Path(error) => write!(f, "{error}"),
            Self::DuplicateCapture(name) => {
                write!(
                    f,
                    "capture `{name}` is declared more than once on this path"
                )
            }
            Self::MissingCapture(name) => {
                write!(f, "missing value for capture `{name}`")
            }
            Self::UnexpectedCapture(name) => {
                write!(f, "capture `{name}` is not part of this page's path")
            }
        }
    }
}

impl std::error::Error for TreeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Path(error) => Some(error),
            _ => None,
        }
    }
}

impl From<PathError> for TreeError {
    fn from(error: PathError) -> Self {
        Self::Path(error)
    }
}

/// A pure, directly constructed route-tree model.
///
/// The route macro generates closed route values and does not build this tree
/// at runtime. This model exists as an executable specification for topology,
/// full-path composition, and identity-key computation; tests and prototypes
/// construct it directly so those rules are proven before macro codegen relies
/// on them.
///
/// A tree always starts with one implicit root node at [`RouteTree::root`].
/// Scopes and layouts may contain children. Pages are always leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteTree {
    nodes: Vec<RouteNode>,
}

impl Default for RouteTree {
    fn default() -> Self {
        Self::new()
    }
}

impl RouteTree {
    /// Create a tree containing only its implicit root node.
    pub fn new() -> Self {
        Self {
            nodes: vec![RouteNode {
                parent: None,
                kind: NodeKind::Root,
            }],
        }
    }

    /// The implicit root node id.
    pub fn root(&self) -> NodeId {
        NodeId::new(0)
    }

    /// Look up a node by id.
    pub fn node(&self, id: NodeId) -> Option<&RouteNode> {
        self.nodes.get(id.index() as usize)
    }

    /// Node ids of every page in declaration order.
    pub fn pages(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| matches!(node.kind, NodeKind::Page(_)))
            .map(|(index, _)| NodeId::new(index as u32))
    }

    /// Add a path scope under `parent`.
    ///
    /// Scope patterns use [`Pattern::parse_prefix`], so catch-alls are
    /// rejected. Capture names must be unique along the full path.
    pub fn add_scope(&mut self, parent: NodeId, pattern: &str) -> Result<NodeId, TreeError> {
        self.ensure_can_have_children(parent)?;
        let pattern = Pattern::parse_prefix(pattern)?;
        self.check_new_captures(parent, &pattern)?;
        Ok(self.push(parent, NodeKind::Scope(pattern)))
    }

    /// Add a layout block under `parent`.
    ///
    /// Layouts contribute no path segments; they add a persistent runtime node
    /// around the pages inside their lexical block.
    pub fn add_layout(&mut self, parent: NodeId) -> Result<NodeId, TreeError> {
        self.ensure_can_have_children(parent)?;
        Ok(self.push(parent, NodeKind::Layout))
    }

    /// Add a page leaf under `parent`.
    ///
    /// Page patterns use [`Pattern::parse`], so a final catch-all is allowed.
    /// Capture names must be unique along the full path.
    pub fn add_page(&mut self, parent: NodeId, pattern: &str) -> Result<NodeId, TreeError> {
        self.ensure_can_have_children(parent)?;
        let pattern = Pattern::parse(pattern)?;
        self.check_new_captures(parent, &pattern)?;
        Ok(self.push(parent, NodeKind::Page(pattern)))
    }

    /// Compose the full pattern for a page from its enclosing scopes and entry.
    pub fn page_pattern(&self, page: NodeId) -> Result<Pattern, TreeError> {
        let entry = match &self.node_or_err(page)?.kind {
            NodeKind::Page(pattern) => pattern.clone(),
            _ => return Err(TreeError::NotAPage(page)),
        };

        let path = self.path_nodes(page)?;
        let mut full = Pattern::root();
        for id in path {
            if id == page {
                break;
            }
            if let NodeKind::Scope(pattern) = &self.node_or_err(id)?.kind {
                full = full.join(pattern)?;
            }
        }
        full = full.join(&entry)?;
        Ok(full)
    }

    /// Compute the layout chain and identity keys for a matched page.
    ///
    /// `captures` supplies the raw matched values for every capture introduced
    /// on the page's path (scopes, the page entry, and a page wildcard). The
    /// returned chain contains one key per enclosing layout from outermost to
    /// innermost plus the page key.
    ///
    /// A layout key includes captures introduced by scopes at or above that
    /// layout, but not captures introduced in scopes below it. A page key
    /// includes every capture on its path.
    pub fn chain_keys(
        &self,
        page: NodeId,
        captures: &[(&str, &str)],
    ) -> Result<RouteChain, TreeError> {
        let page_kind = &self.node_or_err(page)?.kind;
        if !matches!(page_kind, NodeKind::Page(_)) {
            return Err(TreeError::NotAPage(page));
        }

        let path = self.path_nodes(page)?;
        let required = self.capture_names_on_path(&path)?;

        for (name, _) in captures {
            if !required.iter().any(|required| required == name) {
                return Err(TreeError::UnexpectedCapture((*name).to_owned()));
            }
        }
        for name in &required {
            if !captures.iter().any(|(provided, _)| provided == name) {
                return Err(TreeError::MissingCapture(name.clone()));
            }
        }

        let mut identity: Vec<Capture> = Vec::new();
        let mut layouts = Vec::new();
        let mut page_key = None;

        for id in path {
            match &self.node_or_err(id)?.kind {
                NodeKind::Root => {}
                NodeKind::Scope(pattern) => {
                    for name in pattern.captures() {
                        identity.push(Capture::new(name, lookup_capture(captures, name)));
                    }
                }
                NodeKind::Layout => {
                    layouts.push(InstanceKey::new(id, identity.clone()));
                }
                NodeKind::Page(pattern) => {
                    for name in pattern.captures() {
                        identity.push(Capture::new(name, lookup_capture(captures, name)));
                    }
                    page_key = Some(InstanceKey::new(id, identity.clone()));
                }
            }
        }

        let page_key = page_key.expect("path_nodes ends at the validated page");
        Ok(RouteChain::new(layouts, page_key))
    }

    fn node_or_err(&self, id: NodeId) -> Result<&RouteNode, TreeError> {
        self.node(id).ok_or(TreeError::UnknownNode(id))
    }

    fn push(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = NodeId::new(self.nodes.len() as u32);
        self.nodes.push(RouteNode {
            parent: Some(parent),
            kind,
        });
        id
    }

    fn ensure_can_have_children(&self, parent: NodeId) -> Result<(), TreeError> {
        match &self.node_or_err(parent)?.kind {
            NodeKind::Page(_) => Err(TreeError::PageHasChildren(parent)),
            _ => Ok(()),
        }
    }

    /// Root-to-node path, inclusive.
    fn path_nodes(&self, node: NodeId) -> Result<Vec<NodeId>, TreeError> {
        let mut path = Vec::new();
        let mut current = Some(node);
        while let Some(id) = current {
            let entry = self.node_or_err(id)?;
            path.push(id);
            current = entry.parent;
        }
        path.reverse();
        Ok(path)
    }

    fn capture_names_on_path(&self, path: &[NodeId]) -> Result<Vec<String>, TreeError> {
        let mut names = Vec::new();
        for id in path {
            match &self.node_or_err(*id)?.kind {
                NodeKind::Scope(pattern) | NodeKind::Page(pattern) => {
                    names.extend(pattern.captures().map(str::to_owned));
                }
                NodeKind::Root | NodeKind::Layout => {}
            }
        }
        Ok(names)
    }

    fn check_new_captures(&self, parent: NodeId, pattern: &Pattern) -> Result<(), TreeError> {
        let ancestors = self.ancestor_capture_names(parent)?;
        for name in pattern.captures() {
            if ancestors.iter().any(|ancestor| ancestor == name) {
                return Err(TreeError::DuplicateCapture(name.to_owned()));
            }
        }
        Ok(())
    }

    fn ancestor_capture_names(&self, parent: NodeId) -> Result<Vec<String>, TreeError> {
        let path = self.path_nodes(parent)?;
        let mut names = Vec::new();
        for id in path {
            if let NodeKind::Scope(pattern) = &self.node_or_err(id)?.kind {
                names.extend(pattern.captures().map(str::to_owned));
            }
        }
        Ok(names)
    }
}

fn lookup_capture<'a>(captures: &'a [(&str, &str)], name: &str) -> &'a str {
    captures
        .iter()
        .find(|(provided, _)| *provided == name)
        .map(|(_, value)| *value)
        .expect("capture presence was validated above")
}
