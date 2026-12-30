mod support;

use sundae_core::{
    Delivery, InstanceIdAllocator, InstanceSet, RouteChain, TransitionOutcome, plan_transition,
};
use support::{chain, demo};

fn mount(
    set: &mut InstanceSet,
    allocator: &mut InstanceIdAllocator,
    target: &RouteChain,
) -> TransitionOutcome {
    let outcome = set.apply(target, allocator);
    assert_eq!(set.chain().as_ref(), Some(target));
    outcome
}

#[test]
fn initial_mount_allocates_ids_in_initialization_order() {
    let demo = demo();
    let target = chain(&demo, demo.posts, &[("id", "1")]);
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    assert_eq!(set.chain(), None);
    assert!(set.layouts().is_empty());
    assert!(set.page().is_none());

    let outcome = mount(&mut set, &mut allocator, &target);

    assert_eq!(outcome.unmounted_page, None);
    assert!(outcome.unmounted_layouts.is_empty());
    assert_eq!(outcome.mounted_layouts.len(), 3);
    assert!(outcome.mounted_page.is_some());

    for (index, key) in target.layouts().iter().enumerate() {
        assert_eq!(set.layouts()[index].key(), key);
        assert_eq!(set.layouts()[index].id(), outcome.mounted_layouts[index]);
    }
    assert_eq!(set.page().unwrap().key(), target.page());
    assert_eq!(set.page().unwrap().id(), outcome.mounted_page.unwrap());

    let mounted_ids: Vec<u64> = outcome
        .mounted_layouts
        .iter()
        .chain(outcome.mounted_page.iter())
        .map(|id| id.get())
        .collect();
    assert_eq!(mounted_ids, [1, 2, 3, 4]);
    assert!(mounted_ids.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn results_for_replaced_instances_are_rejected() {
    let demo = demo();
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    let first = chain(&demo, demo.posts, &[("id", "1")]);
    let initial = mount(&mut set, &mut allocator, &first);

    let shell_id = initial.mounted_layouts[0];
    let users_id = initial.mounted_layouts[1];
    let old_tabs_id = initial.mounted_layouts[2];
    let old_page_id = initial.mounted_page.unwrap();

    let second = chain(&demo, demo.posts, &[("id", "2")]);
    let outcome = mount(&mut set, &mut allocator, &second);

    assert_eq!(outcome.unmounted_page, Some(old_page_id));
    assert_eq!(outcome.unmounted_layouts, [old_tabs_id]);
    assert_eq!(outcome.mounted_layouts.len(), 1);
    let new_tabs_id = outcome.mounted_layouts[0];
    let new_page_id = outcome.mounted_page.unwrap();

    // The kept prefix retains its ids; only the suffix is fresh.
    assert_eq!(set.layouts()[0].id(), shell_id);
    assert_eq!(set.layouts()[1].id(), users_id);
    assert_eq!(set.layouts()[2].id(), new_tabs_id);
    assert_eq!(set.page().unwrap().id(), new_page_id);
    assert_ne!(new_tabs_id, old_tabs_id);
    assert_ne!(new_page_id, old_page_id);

    // A late result from the old user_tabs/page (user 1) must not reach the
    // freshly mounted instances (user 2).
    for stale in [old_tabs_id, old_page_id] {
        assert!(!set.is_live(stale));
        assert_eq!(set.accept(Delivery::new(stale, "late")), None);
    }
    for live in [shell_id, users_id, new_tabs_id, new_page_id] {
        assert!(set.is_live(live));
        assert_eq!(set.accept(Delivery::new(live, "ok")), Some("ok"));
    }
}

#[test]
fn unmount_order_is_page_first_then_innermost_layout_first() {
    let demo = demo();
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let initial = mount(&mut set, &mut allocator, &posts);
    let shell_id = initial.mounted_layouts[0];
    let users_id = initial.mounted_layouts[1];
    let tabs_id = initial.mounted_layouts[2];
    let page_id = initial.mounted_page.unwrap();

    let home = chain(&demo, demo.home, &[]);
    let outcome = mount(&mut set, &mut allocator, &home);

    assert_eq!(outcome.unmounted_page, Some(page_id));
    assert_eq!(outcome.unmounted_layouts, [tabs_id, users_id]);
    assert!(outcome.mounted_layouts.is_empty());
    assert!(outcome.mounted_page.is_some());

    assert_eq!(set.layouts().len(), 1);
    assert_eq!(set.layouts()[0].id(), shell_id);
    assert_eq!(set.page().unwrap().id(), outcome.mounted_page.unwrap());

    for stale in [tabs_id, users_id, page_id] {
        assert!(!set.is_live(stale));
    }
    assert!(set.is_live(shell_id));
}

#[test]
fn swapping_layout_blocks_keeps_the_common_root_layout() {
    let demo = demo();
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let initial = mount(&mut set, &mut allocator, &posts);
    let shell_id = initial.mounted_layouts[0];
    let users_id = initial.mounted_layouts[1];
    let tabs_id = initial.mounted_layouts[2];
    let old_page = initial.mounted_page.unwrap();

    let login = chain(&demo, demo.login, &[]);
    let outcome = mount(&mut set, &mut allocator, &login);

    assert_eq!(outcome.unmounted_page, Some(old_page));
    assert_eq!(outcome.unmounted_layouts, [tabs_id, users_id]);
    assert_eq!(outcome.mounted_layouts.len(), 1);
    let auth_id = outcome.mounted_layouts[0];
    let login_id = outcome.mounted_page.unwrap();

    assert_eq!(set.layouts()[0].id(), shell_id);
    assert_eq!(set.layouts()[1].id(), auth_id);
    assert_eq!(set.page().unwrap().id(), login_id);
    assert_eq!(set.layouts()[1].key(), &login.layouts()[1]);
    assert_eq!(set.page().unwrap().key(), login.page());
}

#[test]
fn page_only_change_reuses_all_layouts() {
    let demo = demo();
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let initial = mount(&mut set, &mut allocator, &posts);
    let page_id = initial.mounted_page.unwrap();
    let layout_ids: Vec<_> = set.layouts().iter().map(|layout| layout.id()).collect();

    let settings = chain(&demo, demo.settings, &[("id", "1")]);
    let outcome = mount(&mut set, &mut allocator, &settings);

    assert_eq!(outcome.unmounted_page, Some(page_id));
    assert!(outcome.unmounted_layouts.is_empty());
    assert!(outcome.mounted_layouts.is_empty());
    assert!(outcome.mounted_page.is_some());
    assert_eq!(
        set.layouts()
            .iter()
            .map(|layout| layout.id())
            .collect::<Vec<_>>(),
        layout_ids
    );
    assert!(!set.is_live(page_id));
    assert_eq!(set.accept(Delivery::new(page_id, "stale")), None);
}

#[test]
fn applying_an_identical_chain_is_a_noop() {
    let demo = demo();
    let mut allocator = InstanceIdAllocator::new();
    let mut set = InstanceSet::new();

    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    mount(&mut set, &mut allocator, &posts);
    let before = set.clone();

    let outcome = mount(&mut set, &mut allocator, &posts);
    assert_eq!(outcome.unmounted_page, None);
    assert!(outcome.unmounted_layouts.is_empty());
    assert!(outcome.mounted_layouts.is_empty());
    assert_eq!(outcome.mounted_page, None);
    assert_eq!(set, before);
}

#[test]
fn apply_plan_and_apply_produce_the_same_transition() {
    let demo = demo();
    let target = chain(&demo, demo.posts, &[("id", "7")]);

    let mut set_by_apply = InstanceSet::new();
    let mut allocator_a = InstanceIdAllocator::new();
    let outcome_a = set_by_apply.apply(&target, &mut allocator_a);

    let mut set_by_plan = InstanceSet::new();
    let mut allocator_b = InstanceIdAllocator::new();
    let plan = plan_transition(set_by_plan.chain().as_ref(), &target);
    let outcome_b = set_by_plan.apply_plan(&plan, &mut allocator_b);

    assert_eq!(outcome_a, outcome_b);
    assert_eq!(set_by_apply, set_by_plan);
    assert_eq!(allocator_a.allocate(), allocator_b.allocate());
}
