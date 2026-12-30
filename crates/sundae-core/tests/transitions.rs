mod support;

use sundae_core::{InstanceKey, NodeId, RouteChain, plan_transition};
use support::{chain, demo};

fn synthetic(node: u32) -> InstanceKey {
    InstanceKey::new(NodeId::new(node), [])
}

#[test]
fn switching_pages_inside_the_same_layout_keeps_every_layout() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let settings = chain(&demo, demo.settings, &[("id", "1")]);

    let plan = plan_transition(Some(&posts), &settings);
    assert_eq!(plan.kept_layouts(), 3);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(settings.page()));
    assert!(!plan.is_noop());
}

#[test]
fn index_page_inside_a_layout_block_keeps_the_block() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let overview = chain(&demo, demo.overview, &[("id", "1")]);

    let plan = plan_transition(Some(&posts), &overview);
    assert_eq!(plan.kept_layouts(), 3);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(overview.page()));
}

#[test]
fn changing_an_identity_capture_remounts_the_introducing_layout_and_below() {
    let demo = demo();
    let first = chain(&demo, demo.posts, &[("id", "1")]);
    let second = chain(&demo, demo.posts, &[("id", "2")]);

    let plan = plan_transition(Some(&first), &second);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 1);
    assert_eq!(plan.mount_layouts(), &second.layouts()[2..]);
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(second.page()));
}

#[test]
fn leaving_a_layout_unmounts_it_and_the_page() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let users_index = chain(&demo, demo.users_index, &[]);

    let plan = plan_transition(Some(&posts), &users_index);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 1);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(users_index.page()));
}

#[test]
fn leaving_a_section_keeps_only_the_outer_layout() {
    let demo = demo();
    let users_index = chain(&demo, demo.users_index, &[]);
    let home = chain(&demo, demo.home, &[]);

    let plan = plan_transition(Some(&users_index), &home);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 1);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(home.page()));
}

#[test]
fn a_scope_sibling_outside_the_layout_block_drops_the_block() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let billing = chain(&demo, demo.billing, &[("id", "1")]);
    let about = chain(&demo, demo.about, &[]);

    let plan = plan_transition(Some(&posts), &billing);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 1);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(billing.page()));

    let plan = plan_transition(Some(&posts), &about);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 2);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(about.page()));
}

#[test]
fn sibling_layout_blocks_swap_under_the_root_layout() {
    let demo = demo();
    let posts = chain(&demo, demo.posts, &[("id", "1")]);
    let login = chain(&demo, demo.login, &[]);
    let register = chain(&demo, demo.register, &[]);

    let plan = plan_transition(Some(&posts), &login);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 2);
    assert_eq!(plan.mount_layouts(), &login.layouts()[1..]);
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(login.page()));

    let plan = plan_transition(Some(&login), &register);
    assert_eq!(plan.kept_layouts(), 2);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(register.page()));
}

#[test]
fn changing_a_wildcard_remounts_only_the_page() {
    let demo = demo();
    let first = chain(&demo, demo.files, &[("rest", "a/b")]);
    let second = chain(&demo, demo.files, &[("rest", "a/c")]);

    let plan = plan_transition(Some(&first), &second);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(second.page()));
}

#[test]
fn identical_chains_produce_a_noop_plan() {
    let demo = demo();
    let chain = chain(&demo, demo.posts, &[("id", "1")]);

    // Query and fragment changes never alter the chain, so the router reaches
    // the same no-op plan while extractors still observe new route context.
    let plan = plan_transition(Some(&chain), &chain);
    assert!(plan.is_noop());
    assert_eq!(plan.kept_layouts(), 3);
    assert_eq!(plan.unmount_layouts(), 0);
    assert!(plan.mount_layouts().is_empty());
    assert!(!plan.unmount_page());
    assert_eq!(plan.mount_page(), None);
}

#[test]
fn initial_mount_plan_includes_the_full_chain() {
    let demo = demo();
    let chain = chain(&demo, demo.posts, &[("id", "1")]);

    let plan = plan_transition(None, &chain);
    assert_eq!(plan.kept_layouts(), 0);
    assert_eq!(plan.unmount_layouts(), 0);
    assert_eq!(plan.mount_layouts(), chain.layouts());
    assert!(!plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(chain.page()));
    assert!(!plan.is_noop());
}

#[test]
fn a_new_layout_above_the_same_page_still_remounts_the_page() {
    let a = synthetic(1);
    let b = synthetic(2);
    let page = synthetic(3);

    let current = RouteChain::new([a.clone()], page.clone());
    let target = RouteChain::new([a.clone(), b.clone()], page.clone());

    let plan = plan_transition(Some(&current), &target);
    assert_eq!(plan.kept_layouts(), 1);
    assert_eq!(plan.unmount_layouts(), 0);
    assert_eq!(plan.mount_layouts(), &[b]);
    assert!(plan.unmount_page());
    assert_eq!(plan.mount_page(), Some(&page));
}
