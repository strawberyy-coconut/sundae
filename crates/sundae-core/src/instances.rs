use crate::{
    InstanceId, InstanceIdAllocator, InstanceKey, RouteChain, TransitionPlan, plan_transition,
};

/// A currently mounted page or layout instance without its user state.
///
/// Generated application code owns the typed state for instances; this record
/// gives the framework the identity and liveness checks every owner needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveInstance {
    key: InstanceKey,
    id: InstanceId,
}

impl LiveInstance {
    /// The route identity of the mounted instance.
    pub fn key(&self) -> &InstanceKey {
        &self.key
    }

    /// The unique id of this mount.
    pub fn id(&self) -> InstanceId {
        self.id
    }
}

/// A message or task result addressed to a particular instance.
///
/// Results produced by page- or layout-owned work carry the id of the instance
/// that started the work. Deliver it through [`InstanceSet::accept`] before
/// applying it so a result from an unmounted instance is discarded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery<M> {
    /// The instance the result was addressed to.
    pub target: InstanceId,
    /// The message or result payload.
    pub message: M,
}

impl<M> Delivery<M> {
    /// Address a payload to an instance.
    pub fn new(target: InstanceId, message: M) -> Self {
        Self { target, message }
    }
}

/// What happened when a plan was applied to an [`InstanceSet`].
///
/// Unmounted layout ids are listed innermost first (the order they are
/// dropped). Mounted layout ids are listed outermost first (the order they are
/// initialized), followed by the mounted page id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransitionOutcome {
    /// The page that was dropped, if the page was remounted.
    pub unmounted_page: Option<InstanceId>,
    /// Dropped layout instances, innermost first.
    pub unmounted_layouts: Vec<InstanceId>,
    /// New layout instances, outermost first.
    pub mounted_layouts: Vec<InstanceId>,
    /// The new page instance, if the page was mounted.
    pub mounted_page: Option<InstanceId>,
}

/// Tracks the active layout chain and page by identity and liveness.
///
/// State is intentionally not stored here: generated code keeps the typed
/// layout and page state and uses this set to know which keys are active,
/// which instances are kept across a transition, and which deliveries are
/// stale.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceSet {
    layouts: Vec<LiveInstance>,
    page: Option<LiveInstance>,
}

impl InstanceSet {
    /// Create an empty set with no mounted page or layouts.
    pub fn new() -> Self {
        Self::default()
    }

    /// Layout instances from outermost to innermost.
    pub fn layouts(&self) -> &[LiveInstance] {
        &self.layouts
    }

    /// The mounted page, if any.
    pub fn page(&self) -> Option<&LiveInstance> {
        self.page.as_ref()
    }

    /// The current chain, or `None` when no page is mounted.
    pub fn chain(&self) -> Option<RouteChain> {
        let page = self.page.as_ref()?;
        let layouts = self.layouts.iter().map(|layout| layout.key.clone());
        Some(RouteChain::new(layouts, page.key.clone()))
    }

    /// Whether `id` belongs to a currently mounted layout or page.
    pub fn is_live(&self, id: InstanceId) -> bool {
        self.page.as_ref().is_some_and(|page| page.id == id)
            || self.layouts.iter().any(|layout| layout.id == id)
    }

    /// Accept a delivery only if its target is still mounted.
    ///
    /// Returns `None` for stale deliveries, dropping the payload without
    /// touching current page or layout state.
    pub fn accept<M>(&self, delivery: Delivery<M>) -> Option<M> {
        self.is_live(delivery.target).then_some(delivery.message)
    }

    /// Compare the current chain with `target` and apply the resulting plan.
    ///
    /// With no mounted page this mounts the entire target chain.
    pub fn apply(
        &mut self,
        target: &RouteChain,
        allocator: &mut InstanceIdAllocator,
    ) -> TransitionOutcome {
        let plan = plan_transition(self.chain().as_ref(), target);
        self.apply_plan(&plan, allocator)
    }

    /// Apply a previously computed plan.
    ///
    /// The plan must have been produced for this set's current chain. This
    /// separation lets the router evaluate guards or other policy before
    /// committing a transition.
    pub fn apply_plan(
        &mut self,
        plan: &TransitionPlan,
        allocator: &mut InstanceIdAllocator,
    ) -> TransitionOutcome {
        debug_assert!(
            plan.kept_layouts() == plan.kept_layouts().min(self.layouts.len())
                && plan.kept_layouts() + plan.unmount_layouts() == self.layouts.len(),
            "transition plan does not match the active layout chain"
        );
        debug_assert!(
            !plan.unmount_page() || self.page.is_some() || plan.kept_layouts() == 0,
            "transition plan tries to unmount a missing page"
        );

        let unmounted_page = if plan.unmount_page() {
            self.page.take().map(|page| page.id)
        } else {
            None
        };

        let mut unmounted_layouts = Vec::with_capacity(plan.unmount_layouts());
        for _ in 0..plan.unmount_layouts() {
            if let Some(layout) = self.layouts.pop() {
                unmounted_layouts.push(layout.id);
            }
        }

        let mut mounted_layouts = Vec::with_capacity(plan.mount_layouts().len());
        for key in plan.mount_layouts() {
            let id = allocator.allocate();
            self.layouts.push(LiveInstance {
                key: key.clone(),
                id,
            });
            mounted_layouts.push(id);
        }

        let mounted_page = if let Some(key) = plan.mount_page() {
            let id = allocator.allocate();
            self.page = Some(LiveInstance {
                key: key.clone(),
                id,
            });
            Some(id)
        } else {
            None
        };

        TransitionOutcome {
            unmounted_page,
            unmounted_layouts,
            mounted_layouts,
            mounted_page,
        }
    }
}
