use std::fmt;

/// Identifies a node in the declared route tree.
///
/// Node ids are assigned by the route table (or by a test tree) and are stable
/// for the lifetime of the application. Layouts and pages each have their own
/// node id; scopes also have nodes so topology can be inspected, but scopes
/// never create runtime instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u32);

impl NodeId {
    /// Construct a node id from its route-tree index.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The route-tree index of this node.
    pub const fn index(self) -> u32 {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "node#{}", self.0)
    }
}

/// Identifies one mounted page or layout instance.
///
/// Every mount allocates a fresh id from an [`InstanceIdAllocator`]. Ids are
/// never reused, so a message or task result addressed to an old instance is
/// recognized as stale even when the new instance has the same route key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceId(u64);

impl InstanceId {
    /// The raw monotonically increasing value, useful for logs and tests.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for InstanceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "instance#{}", self.0)
    }
}

/// Allocates unique instance ids for one application run.
///
/// The allocator is deliberately not cloneable: two allocators sharing a
/// counter state would be able to hand out the same id twice.
#[derive(Debug)]
pub struct InstanceIdAllocator {
    next: u64,
}

impl Default for InstanceIdAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl InstanceIdAllocator {
    /// Create an allocator whose first id is `instance#1`.
    pub fn new() -> Self {
        Self { next: 1 }
    }

    /// Allocate a fresh unique instance id.
    pub fn allocate(&mut self) -> InstanceId {
        let id = InstanceId(self.next);
        self.next = self
            .next
            .checked_add(1)
            .expect("instance id space exhausted");
        id
    }
}

/// One identity-bearing capture value included in an instance key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Capture {
    /// The capture name declared on a scope or page.
    pub name: String,
    /// The canonical value used for identity comparison.
    pub value: String,
}

impl Capture {
    /// Construct a capture pair.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

/// The identity of a route-tree node instance.
///
/// A key is the node id plus every identity-bearing capture introduced at or
/// above that node. Captures are stored sorted by name so two keys with the
/// same values compare equal regardless of how they were collected.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InstanceKey {
    node: NodeId,
    captures: Vec<Capture>,
}

impl InstanceKey {
    /// Build a key for `node` with the supplied identity captures.
    ///
    /// Capture names are expected to be unique; duplicate names trip a debug
    /// assertion and are otherwise sorted together for comparison.
    pub fn new(node: NodeId, captures: impl IntoIterator<Item = Capture>) -> Self {
        let mut captures: Vec<Capture> = captures.into_iter().collect();
        captures.sort_by(|a, b| a.name.cmp(&b.name));
        debug_assert!(
            captures.windows(2).all(|pair| pair[0].name != pair[1].name),
            "duplicate capture in instance key for {node}"
        );
        Self { node, captures }
    }

    /// The route-tree node this key identifies.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// The identity captures, sorted by name.
    pub fn captures(&self) -> &[Capture] {
        &self.captures
    }

    /// Look up one identity capture value by name.
    pub fn capture(&self, name: &str) -> Option<&str> {
        self.captures
            .iter()
            .find(|capture| capture.name == name)
            .map(|capture| capture.value.as_str())
    }
}
