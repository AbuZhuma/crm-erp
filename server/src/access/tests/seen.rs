//! Whose records a member sees (docs/006): the hierarchy and the rules over it.

use super::super::visibility::Visible;
use super::Ws;

/// ceo ⊃ head ⊃ staff, and head2 beside head.
pub(super) fn company() -> Ws {
    let mut w = Ws::new();
    w.position("ceo", None)
        .position("head", Some("ceo"))
        .position("staff", Some("head"))
        .position("head2", Some("ceo"))
        .member("a", &["ceo"])
        .member("b", &["head"])
        .member("c", &["staff"])
        .member("e", &["head2"])
        .member("d", &[]);
    w
}

#[test]
fn hierarchy_sees_down_not_up() {
    let w = company();
    assert!(w.sees("a", "b") && w.sees("a", "c") && w.sees("a", "e"));
    assert!(w.sees("b", "c"));
    assert!(!w.sees("b", "a") && !w.sees("b", "e"));
    assert!(!w.sees("c", "b"));
    assert!(w.sees("c", "c"), "everyone sees themself");
    assert!(
        !w.sees("d", "a") && !w.sees("d", "c"),
        "no position: only own"
    );
    assert!(w.sees("boss", "d"), "the owner sees everyone");
    assert!(
        !w.sees("a", "d"),
        "people without a position are not below anyone"
    );
}

#[test]
fn several_positions_add_up() {
    let mut w = company();
    w.member("m", &["staff", "head2"]);
    assert!(w.sees("m", "c") && w.sees("m", "e"));
    assert!(!w.sees("m", "b"));
}

#[test]
fn rules_override_the_hierarchy() {
    let mut w = company();
    w.rule("member:b", "member:c", false);
    assert!(!w.sees("b", "c"), "hide one person");
    w.rule("position:staff", "position:head", true);
    assert!(w.sees("c", "b"), "a position may see its manager");
    w.rule("member:a", "subtree:head", false);
    assert!(!w.sees("a", "b") && !w.sees("a", "c") && w.sees("a", "e"));
    w.rule("member:a", "member:c", true);
    assert!(w.sees("a", "c"), "a member target beats a subtree target");
    w.rule("member:a", "member:c", false);
    assert!(!w.sees("a", "c"), "hide beats see at equal specificity");
    w.rule("position:head", "member:e", true)
        .rule("member:b", "member:e", false);
    assert!(!w.sees("b", "e"), "the member rule beats the position rule");
    w.rule("member:c", "member:c", false);
    assert!(w.sees("c", "c"), "nobody is hidden from themself");
}

#[test]
fn everyone_visible_is_all() {
    let w = company();
    let snap = w.snap();
    assert!(matches!(snap.rights("boss").visible, Visible::All));
    assert!(matches!(snap.rights("c").visible, Visible::Only(_)));
}
