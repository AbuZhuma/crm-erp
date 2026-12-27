//! Every rule of docs/006 as a case, and `explain` against the fast check.

use super::model::{Assignment, Data, Grant, MemberInfo, Rule};
use super::rights::explain;
use super::*;

const READ: &str = "records.read";

pub(super) struct Ws {
    d: Data,
    n: usize,
}

pub(super) fn s(x: &str) -> String {
    x.to_string()
}

impl Ws {
    /// Sections `top` ⊃ `sub`; collection `c` in `sub`, `c2` in `top`. Member `boss` owns it.
    fn new() -> Self {
        let mut d = Data {
            owner: s("boss"),
            ..Data::default()
        };
        d.sections.insert(s("top"), None);
        d.sections.insert(s("sub"), Some(s("top")));
        d.collections.insert(s("c"), s("sub"));
        d.collections.insert(s("c2"), s("top"));
        d.roles
            .insert(s("core.viewer"), vec![s(READ), s("field.read")]);
        let mut w = Ws { d, n: 0 };
        w.member("boss", &[]);
        w
    }

    fn id(&mut self) -> String {
        self.n += 1;
        format!("x{}", self.n)
    }

    fn member(&mut self, id: &str, positions: &[&str]) -> &mut Self {
        let info = MemberInfo {
            active: true,
            positions: positions.iter().map(|p| s(p)).collect(),
        };
        self.d.members.insert(s(id), info);
        self
    }

    fn position(&mut self, id: &str, parent: Option<&str>) -> &mut Self {
        self.d.positions.insert(s(id), parent.map(s));
        self
    }

    fn grant(&mut self, subject: &str, atom: &str, scope: &str, allow: bool) -> &mut Self {
        let id = self.id();
        self.d.grants.push(Grant {
            id,
            subject: Subject::parse(subject).unwrap(),
            permission: s(atom),
            scope: Scope::parse(scope).unwrap(),
            allow,
        });
        self
    }

    fn role(&mut self, role: &str, subject: &str, scope: &str) -> &mut Self {
        let id = self.id();
        self.d.assignments.push(Assignment {
            id,
            role: s(role),
            subject: Subject::parse(subject).unwrap(),
            scope: Scope::parse(scope).unwrap(),
        });
        self
    }

    fn rule(&mut self, subject: &str, target: &str, allow: bool) -> &mut Self {
        let id = self.id();
        self.d.rules.push(Rule {
            id,
            subject: Subject::parse(subject).unwrap(),
            target: Target::parse(target).unwrap(),
            allow,
        });
        self
    }

    fn snap(&self) -> Snapshot {
        Snapshot::new(1, self.d.clone())
    }

    /// The fast check, after making sure `explain` says the same.
    #[track_caller]
    fn can(&self, member: &str, atom: &str, scope: &str) -> bool {
        let snap = self.snap();
        let scope = Scope::parse(scope).unwrap();
        let fast = snap.rights(member).can(&snap, atom, &scope);
        let slow = explain(&snap, member, atom, &scope);
        assert_eq!(fast, slow.allowed, "explain disagrees: {slow:?}");
        fast
    }

    #[track_caller]
    fn sees(&self, viewer: &str, other: &str) -> bool {
        let snap = self.snap();
        let fast = snap.rights(viewer).visible.sees(other);
        let slow = visibility::explain(&snap, viewer, other);
        assert_eq!(fast, slow.visible, "explain disagrees: {slow:?}");
        fast
    }
}

#[test]
fn owner_may_everything_and_nothing_means_no() {
    let mut w = Ws::new();
    w.member("ann", &[]);
    assert!(w.can("boss", "access.manage", "workspace"));
    assert!(w.can("boss", "field.write", "field:c:title"));
    assert!(!w.can("ann", READ, "collection:c"));
    assert!(!w.can("nobody", READ, "collection:c"));
}

#[test]
fn a_role_gives_its_permissions_on_its_object_and_below() {
    let mut w = Ws::new();
    w.member("ann", &[])
        .role("core.viewer", "member:ann", "section:top");
    assert!(
        w.can("ann", READ, "collection:c"),
        "subsection's collection"
    );
    assert!(w.can("ann", READ, "collection:c2"));
    assert!(w.can("ann", "field.read", "field:c:title"));
    assert!(
        !w.can("ann", "records.create", "collection:c"),
        "not in the role"
    );
    assert!(!w.can("ann", READ, "workspace"), "not above the object");
}

#[test]
fn subject_comes_first_then_object() {
    let mut w = Ws::new();
    w.position("dept", None)
        .member("ann", &["dept"])
        .role("core.viewer", "member:ann", "field:c:title")
        .grant("position:dept", READ, "workspace", false);
    assert!(w.can("ann", "field.read", "field:c:title"));
    assert!(!w.can("ann", READ, "collection:c"));
    w.grant("member:ann", READ, "workspace", true);
    assert!(w.can("ann", READ, "collection:c"), "member beats position");
    w.grant("position:dept", "field.read", "collection:c", false);
    assert!(
        !w.can("ann", "field.read", "field:c:title"),
        "position deny beats role allow"
    );
}

#[test]
fn narrower_object_wins_for_the_same_subject() {
    let mut w = Ws::new();
    w.member("ann", &[])
        .grant("member:ann", READ, "workspace", true)
        .grant("member:ann", READ, "section:top", false);
    assert!(
        !w.can("ann", READ, "collection:c"),
        "section deny beats workspace allow"
    );
    w.grant("member:ann", READ, "section:sub", true);
    assert!(
        w.can("ann", READ, "collection:c"),
        "the nearer section wins"
    );
    assert!(!w.can("ann", READ, "collection:c2"));
    w.grant("member:ann", "field.read", "collection:c", true)
        .grant("member:ann", "field.read", "field:c:secret", false);
    assert!(w.can("ann", "field.read", "field:c:title"));
    assert!(!w.can("ann", "field.read", "field:c:secret"));
}

#[test]
fn deny_beats_allow_at_equal_specificity() {
    let mut w = Ws::new();
    w.position("a", None)
        .position("b", None)
        .member("ann", &["a", "b"])
        .grant("position:a", READ, "collection:c", true)
        .grant("position:b", READ, "collection:c", false);
    assert!(!w.can("ann", READ, "collection:c"));
}

#[test]
fn inactive_members_have_no_rights() {
    let mut w = Ws::new();
    w.member("ann", &[])
        .grant("member:ann", READ, "workspace", true);
    w.d.members.get_mut("ann").unwrap().active = false;
    assert!(!w.can("ann", READ, "collection:c"));
}

#[test]
fn explain_always_agrees_with_the_check() {
    // A small deterministic generator: many mixed grants, every pair checked.
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let subjects = ["member:ann", "position:p1", "position:p2"];
    let scopes = [
        "workspace",
        "section:top",
        "section:sub",
        "collection:c",
        "collection:c2",
        "field:c:title",
    ];
    for _ in 0..200 {
        let mut w = Ws::new();
        w.position("p1", None)
            .position("p2", Some("p1"))
            .member("ann", &["p1", "p2"]);
        for _ in 0..6 {
            let subject = subjects[next(3) as usize];
            let scope = scopes[next(6) as usize];
            if next(4) == 0 {
                w.role("core.viewer", subject, scope);
            } else {
                w.grant(subject, "field.read", scope, next(2) == 0);
            }
        }
        for scope in scopes {
            w.can("ann", "field.read", scope);
        }
    }
}

#[test]
fn atoms_fit_their_objects() {
    let reg = crate::packages::Registry::default();
    let fits = |atom: &str, scope: &Scope| atoms::fits(&reg, atom, scope);
    let f = |x| Scope::parse(x).unwrap();
    assert!(fits("members.invite", &f("workspace")));
    assert!(!fits("members.invite", &f("section:s")));
    assert!(fits("records.read", &f("collection:c")));
    assert!(!fits("records.read", &f("field:c:x")));
    assert!(fits("field.write", &f("field:c:x")));
    assert!(!fits("nope.nope", &f("workspace")));
    // Steps of own processes and own actions are known by their form (docs/058).
    let own = "0193d2a47c1e7b3a9f003c2d1e0f4a5b";
    assert!(fits(
        &format!("process.own.p{own}.start"),
        &f("collection:c")
    ));
    assert!(fits(&format!("process.own.p{own}.*"), &f("section:s")));
    assert!(fits(&format!("action.own.a{own}"), &f("collection:c")));
    assert!(!fits(&format!("process.own.p{own}.start"), &f("field:c:x")));
    assert!(!fits("process.own.pnope.start", &f("collection:c")));
    assert!(!fits("action.own.anope", &f("collection:c")));
    for bad in [
        "",
        "section:",
        "field:c",
        "field::x",
        "cell:1",
        "workspace:1",
    ] {
        assert!(Scope::parse(bad).is_none(), "{bad}");
    }
    assert_eq!(f("field:c:x").to_string(), "field:c:x");
}

#[test]
fn a_check_is_fast() {
    let mut w = company();
    for i in 0..300 {
        w.grant(
            "position:head",
            READ,
            &format!("collection:k{i}"),
            i % 2 == 0,
        );
    }
    w.role("core.viewer", "member:b", "section:top")
        .grant("member:b", READ, "section:sub", false);
    let snap = w.snap();
    let r = snap.rights("b");
    let scope = Scope::parse("field:c:title").unwrap();
    let n = 100_000;
    let start = std::time::Instant::now();
    let mut yes = 0;
    for _ in 0..n {
        yes += r.can(&snap, "field.read", &scope) as u32;
    }
    let per = start.elapsed() / n;
    assert_eq!(yes, n);
    eprintln!("one check: {per:?}");
    // The target is 1 µs in release; debug builds are slower, so allow more here.
    assert!(
        per < std::time::Duration::from_micros(20),
        "{per:?} per check"
    );
}

mod seen;
use seen::company;
