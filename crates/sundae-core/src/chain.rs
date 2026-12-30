use crate::InstanceKey;

/// The full identity chain for one matched location.
///
/// Layout keys are ordered from the outermost layout to the innermost layout.
/// The page key is the chain's leaf. Query strings and fragments are not part
/// of the chain because they never change identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteChain {
    layouts: Vec<InstanceKey>,
    page: InstanceKey,
}

impl RouteChain {
    /// Build a chain from layout keys (outermost first) and a page key.
    pub fn new(layouts: impl IntoIterator<Item = InstanceKey>, page: InstanceKey) -> Self {
        Self {
            layouts: layouts.into_iter().collect(),
            page,
        }
    }

    /// Layout keys from outermost to innermost.
    pub fn layouts(&self) -> &[InstanceKey] {
        &self.layouts
    }

    /// The leaf page key.
    pub fn page(&self) -> &InstanceKey {
        &self.page
    }

    /// Consume the chain and return its layout keys and page key.
    pub fn into_parts(self) -> (Vec<InstanceKey>, InstanceKey) {
        (self.layouts, self.page)
    }
}

/// The ordered work needed to move from the current chain to a target chain.
///
/// Execution order is fixed:
///
/// 1. unmount the current page, if `unmount_page` is set;
/// 2. unmount the dropped layout suffix, innermost first;
/// 3. mount the new layout suffix, outermost first;
/// 4. initialize the new page, if `mount_page` is set.
///
/// A kept layout prefix is reused with its existing instance ids. Its count is
/// always in `0..=current.layouts().len()` and matches the common prefix of the
/// two layout key lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransitionPlan {
    kept_layouts: usize,
    unmount_page: bool,
    unmount_layouts: usize,
    mount_layouts: Vec<InstanceKey>,
    mount_page: Option<InstanceKey>,
}

impl TransitionPlan {
    /// Number of leading layout instances that stay mounted.
    pub fn kept_layouts(&self) -> usize {
        self.kept_layouts
    }

    /// Whether the current page instance must be dropped.
    pub fn unmount_page(&self) -> bool {
        self.unmount_page
    }

    /// Number of trailing layout instances that must be dropped.
    ///
    /// They are dropped in reverse mount order (innermost first), starting at
    /// index `kept_layouts` of the current chain.
    pub fn unmount_layouts(&self) -> usize {
        self.unmount_layouts
    }

    /// New layout keys to initialize, outermost first.
    pub fn mount_layouts(&self) -> &[InstanceKey] {
        &self.mount_layouts
    }

    /// The new page key to initialize, or `None` when the page is kept.
    pub fn mount_page(&self) -> Option<&InstanceKey> {
        self.mount_page.as_ref()
    }

    /// Whether this transition leaves every mounted instance in place.
    ///
    /// A query-only or fragment-only navigation produces a no-op plan: guards
    /// and extractors observe the new route context, but no state is remounted.
    pub fn is_noop(&self) -> bool {
        !self.unmount_page
            && self.unmount_layouts == 0
            && self.mount_layouts.is_empty()
            && self.mount_page.is_none()
    }
}

/// Compare the current chain with a target chain and plan the transition.
///
/// `None` means no page is currently mounted (initial startup, or after a
/// transition to not-found), so every layout and the page are mounted.
///
/// The layout prefix stays mounted while keys are equal. The first differing
/// layout, every layout below it, and the page are unmounted. A page is kept
/// only when the full layout chain is unchanged and the page key is equal.
/// Query and fragment changes are not represented in either chain, so they
/// produce a no-op plan.
pub fn plan_transition(current: Option<&RouteChain>, target: &RouteChain) -> TransitionPlan {
    let Some(current) = current else {
        return TransitionPlan {
            kept_layouts: 0,
            unmount_page: false,
            unmount_layouts: 0,
            mount_layouts: target.layouts.clone(),
            mount_page: Some(target.page.clone()),
        };
    };

    let kept_layouts = current
        .layouts
        .iter()
        .zip(&target.layouts)
        .take_while(|(current, target)| current == target)
        .count();
    let layouts_unchanged =
        kept_layouts == current.layouts.len() && kept_layouts == target.layouts.len();
    let page_kept = layouts_unchanged && current.page == target.page;

    TransitionPlan {
        kept_layouts,
        unmount_page: !page_kept,
        unmount_layouts: current.layouts.len() - kept_layouts,
        mount_layouts: if page_kept {
            Vec::new()
        } else {
            target.layouts[kept_layouts..].to_vec()
        },
        mount_page: if page_kept {
            None
        } else {
            Some(target.page.clone())
        },
    }
}
