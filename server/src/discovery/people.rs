//! Platform methods of stage 2: members, invitations, positions, roles and access.

use serde_json::{json, Value as Json};

use super::objects::idempotency_key;
use super::{ok, op, path_param, query_param, reference};

const TAG: &str = "access";

fn arr(name: &str) -> Json {
    json!({ "type": "array", "items": reference(name) })
}

fn s() -> Json {
    json!({ "type": "string" })
}
fn s_null() -> Json {
    json!({ "type": ["string", "null"] })
}
fn int() -> Json {
    json!({ "type": "integer" })
}
fn time() -> Json {
    json!({ "type": "string", "format": "date-time" })
}
fn time_null() -> Json {
    json!({ "type": ["string", "null"], "format": "date-time" })
}
fn strings() -> Json {
    json!({ "type": "array", "items": s() })
}
fn effect() -> Json {
    json!({ "enum": ["allow", "deny"] })
}
fn object(props: Json, required: &[&str]) -> Json {
    json!({ "type": "object", "properties": props, "required": required })
}

pub fn add(doc: &mut Json) {
    let ws = || path_param("ws", "Workspace ID");
    let id = |what: &str| path_param("id", &format!("{what} ID"));
    let key = idempotency_key;
    let paths = &mut doc["paths"];
    paths["/workspaces/{ws}/transfer"] = json!({ "post": op("workspaces.transfer", TAG, "Give the workspace to another active member (owner only)", vec![ws(), key()], Some(reference("TransferInput")), vec![ok("200", "The workspace", reference("Workspace"))]) });
    paths["/workspaces/{ws}/leave"] = json!({ "post": op("workspaces.leave", TAG, "Leave the workspace; your records go to `records_to` or the owner", vec![ws(), key()], Some(reference("RecordsTo")), vec![ok("200", "You as a member", reference("Member"))]) });
    paths["/workspaces/{ws}/members"] = json!({
        "get": op("members.list", TAG, "Members you can see", vec![ws()], None, vec![ok("200", "Members", arr("Member"))]),
        "post": op("members.invite", TAG, "Invite an account of this server by its login or ID (members.invite)", vec![ws(), key()], Some(reference("InviteInput")), vec![ok("201", "The invited member", reference("Member"))]),
    });
    paths["/workspaces/{ws}/members/{id}"] = json!({
        "get": op("members.get", TAG, "A member", vec![ws(), id("Member")], None, vec![ok("200", "The member", reference("Member"))]),
        "patch": op("members.update", TAG, "Set positions (members.manage)", vec![ws(), id("Member"), key()], Some(reference("MemberUpdate")), vec![ok("200", "The member", reference("Member"))]),
    });
    paths["/workspaces/{ws}/members/{id}/revoke"] = json!({ "post": op("members.revoke", TAG, "Take back an invitation", vec![ws(), id("Member"), key()], None, vec![ok("200", "The member", reference("Member"))]) });
    paths["/workspaces/{ws}/members/{id}/remove"] = json!({ "post": op("members.remove", TAG, "Remove a member; their records go to `records_to` or you", vec![ws(), id("Member"), key()], Some(reference("RecordsTo")), vec![ok("200", "The member", reference("Member"))]) });
    paths["/workspaces/{ws}/invite-links"] = json!({
        "get": op("invite_links.list", TAG, "Open invitation links, without their addresses (members.invite)", vec![ws()], None, vec![ok("200", "Links", arr("InviteLink"))]),
        "post": op("invite_links.create", TAG, "Make a one-time link to join, valid 7 days; its `url` is shown only now (members.invite; positions need members.manage, roles access.manage)", vec![ws(), key()], Some(reference("InviteLinkInput")), vec![ok("201", "The link with its `url`", reference("InviteLink"))]),
    });
    paths["/workspaces/{ws}/invite-links/{id}/revoke"] = json!({ "post": op("invite_links.revoke", TAG, "Revoke an open invitation link", vec![ws(), id("Invitation link"), key()], None, vec![ok("200", "Revoked", json!({ "type": "object" }))]) });
    paths["/invitations"] = json!({ "get": op("invitations.list", TAG, "Invitations waiting for you", vec![], None, vec![ok("200", "Invitations", arr("Invitation"))]) });
    for (verb, summary) in [("accept", "Join the workspace"), ("decline", "Decline")] {
        paths[format!("/invitations/{{id}}/{verb}")] = json!({ "post": op(&format!("invitations.{verb}"), TAG, summary, vec![id("Invitation"), key()], None, vec![ok("200", "You as a member", reference("Member"))]) });
    }
    for (plural, one, input, update) in [
        ("positions", "Position", "PositionInput", "PositionUpdate"),
        ("roles", "Role", "RoleInput", "RoleUpdate"),
    ] {
        let mut item = json!({
            "patch": op(&format!("{plural}.update"), TAG, "Change", vec![ws(), id(one), key()], Some(reference(update)), vec![ok("200", one, reference(one))]),
        });
        if plural == "positions" {
            item["get"] = op(
                "positions.get",
                TAG,
                one,
                vec![ws(), id(one)],
                None,
                vec![ok("200", one, reference(one))],
            );
        }
        paths[format!("/workspaces/{{ws}}/{plural}")] = json!({
            "get": op(&format!("{plural}.list"), TAG, &format!("All {plural}"), vec![ws()], None, vec![ok("200", one, arr(one))]),
            "post": op(&format!("{plural}.create"), TAG, &format!("New {}", one.to_lowercase()), vec![ws(), key()], Some(reference(input)), vec![ok("201", one, reference(one))]),
        });
        paths[format!("/workspaces/{{ws}}/{plural}/{{id}}")] = item;
        for (verb, summary) in [
            ("archive", "Archive (can be restored)"),
            ("restore", "Restore from the archive"),
        ] {
            paths[format!("/workspaces/{{ws}}/{plural}/{{id}}/{verb}")] = json!({ "post": op(&format!("{plural}.{verb}"), TAG, summary, vec![ws(), id(one), key()], None, vec![ok("200", one, reference(one))]) });
        }
    }
    paths["/workspaces/{ws}/access"] = json!({ "get": op("access.all", TAG, "Assignments, grants and visibility rules (access.manage)", vec![ws()], None, vec![ok("200", "Everything", reference("AccessAll"))]) });
    paths["/workspaces/{ws}/access/explain"] = json!({ "get": op("access.explain", TAG, "Why a member may or may not do something, or see a record", vec![
        ws(),
        query_param("member", "Member ID; yourself when left out (others need access.manage).", s()),
        query_param("permission", "An atom, e.g. records.update.", s()),
        query_param("scope", "workspace, section:<id>, collection:<id> or field:<collection>:<field>.", s()),
        query_param("record", "Record ID: ask about its visibility instead.", s()),
    ], None, vec![ok("200", "The answer", reference("Explained"))]) });
    paths["/workspaces/{ws}/access/mine"] = json!({ "get": op("access.mine", TAG, "Your own rights here: workspace atoms, per section, per collection and per field", vec![ws()], None, vec![ok("200", "Your rights", reference("MyAccess"))]) });
    for (plural, one, input, name) in [
        ("assignments", "Assignment", "AssignmentInput", "unassign"),
        ("grants", "Grant", "GrantInput", "ungrant"),
        (
            "visibility",
            "VisibilityRule",
            "VisibilityRuleInput",
            "unrule",
        ),
    ] {
        paths[format!("/workspaces/{{ws}}/{plural}")] = json!({
            "get": op(&format!("{plural}.list"), TAG, &format!("All {plural}"), vec![ws()], None, vec![ok("200", one, arr(one))]),
            "post": op(&format!("{plural}.create"), TAG, &format!("New {}", one.to_lowercase()), vec![ws(), key()], Some(reference(input)), vec![ok("201", one, reference(one))]),
        });
        paths[format!("/workspaces/{{ws}}/{plural}/{{id}}")] = json!({ "delete": op(&format!("access.{name}"), TAG, "Delete", vec![ws(), id(one), key()], None, vec![ok("200", "What was deleted", object(json!({ "deleted": reference(one) }), &["deleted"]))]) });
    }
    paths["/workspaces/{ws}/records/{id}/owner"] = json!({ "post": op("records.reassign", TAG, "Give a record to another member (records.reassign)", vec![ws(), id("Record"), key()], Some(reference("OwnerInput")), vec![ok("200", "The record", reference("Record"))]) });
}

pub fn schemas() -> Json {
    let candidate = object(
        json!({ "allow": { "type": "boolean" }, "scope": s(), "subject": s(), "by": { "enum": ["member", "position", "role"] }, "grant": s(), "role": s(), "assignment": s(), "rank": {} }),
        &["allow", "scope", "subject", "by"],
    );
    let hit = object(
        json!({ "id": s(), "subject": s(), "target": s(), "allow": { "type": "boolean" } }),
        &[],
    );
    let permission = object(
        json!({ "allowed": { "type": "boolean" }, "reason": { "enum": ["owner", "inactive", "grant", "nothing"] }, "winner": { "anyOf": [candidate.clone(), { "type": "null" }] }, "candidates": { "type": "array", "items": candidate } }),
        &["allowed", "reason", "candidates"],
    );
    let seen = object(
        json!({ "visible": { "type": "boolean" }, "reason": s(), "by_default": { "type": "boolean" }, "winner": {}, "candidates": { "type": "array", "items": hit } }),
        &["visible", "reason"],
    );
    json!({
        "Member": object(json!({
            "id": s(), "user": object(json!({ "public_id": s(), "username": s() }), &["public_id", "username"]),
            "status": { "enum": ["active", "invited", "expired", "declined", "revoked", "left", "removed"] },
            "owner": { "type": "boolean" }, "positions": strings(), "revision": int(),
            "invited_by": s_null(), "invited_at": time_null(), "joined_at": time(), "left_at": time_null(),
        }), &["id", "user", "status", "owner", "positions", "revision"]),
        "InviteInput": object(json!({ "user": { "type": "string", "description": "Login or user ID of an account of this server" }, "positions": strings(), "roles": strings() }), &["user"]),
        "InviteLinkInput": object(json!({ "positions": strings(), "roles": strings() }), &[]),
        "InviteLink": object(json!({ "id": s(), "workspace_id": s(), "roles": strings(), "positions": strings(), "created_by": s_null(), "created_at": time(), "expires_at": time(), "url": { "type": "string", "description": "Only in the answer that made the link" } }), &["id", "roles", "positions", "created_at", "expires_at"]),
        "MemberUpdate": object(json!({ "revision": int(), "positions": strings() }), &["revision", "positions"]),
        "RecordsTo": object(json!({ "records_to": { "type": "string", "description": "Member ID" } }), &[]),
        "TransferInput": object(json!({ "member": s() }), &["member"]),
        "Invitation": object(json!({ "id": s(), "workspace": object(json!({ "id": s(), "name": s() }), &["id", "name"]), "invited_by": s_null(), "invited_at": time(), "expires_at": time() }), &["id", "workspace", "invited_at", "expires_at"]),
        "Position": object(json!({ "id": s(), "parent_id": s_null(), "name": s(), "members": strings(), "revision": int(), "created_at": time(), "archived_at": time_null() }), &["id", "name", "revision"]),
        "PositionInput": object(json!({ "name": s(), "parent_id": s_null() }), &["name"]),
        "PositionUpdate": object(json!({ "revision": int(), "name": s(), "parent_id": s_null() }), &["revision"]),
        "Role": object(json!({ "id": s(), "source": { "enum": ["package", "workspace"] }, "package": s(), "title": {}, "name": s(), "permissions": strings(), "revision": int(), "archived_at": time_null() }), &["id", "source", "permissions"]),
        "RoleInput": object(json!({ "name": s(), "permissions": strings() }), &["name", "permissions"]),
        "RoleUpdate": object(json!({ "revision": int(), "name": s(), "permissions": strings() }), &["revision"]),
        "Assignment": object(json!({ "id": s(), "role": s(), "subject": s(), "scope": s(), "created_at": time() }), &["id", "role", "subject", "scope"]),
        "AssignmentInput": object(json!({ "role": s(), "subject": { "type": "string", "description": "member:<id> or position:<id>" }, "scope": { "type": "string", "description": "workspace, section:<id> or collection:<id>" } }), &["role", "subject", "scope"]),
        "Grant": object(json!({ "id": s(), "subject": s(), "permission": s(), "scope": s(), "effect": effect(), "created_at": time() }), &["id", "subject", "permission", "scope", "effect"]),
        "GrantInput": object(json!({ "subject": s(), "permission": s(), "scope": s(), "effect": effect() }), &["subject", "permission", "scope", "effect"]),
        "VisibilityRule": object(json!({ "id": s(), "subject": s(), "target": s(), "effect": effect(), "created_at": time() }), &["id", "subject", "target", "effect"]),
        "VisibilityRuleInput": object(json!({ "subject": s(), "target": { "type": "string", "description": "member:<id>, position:<id> or subtree:<position>" }, "effect": effect() }), &["subject", "target", "effect"]),
        "MyAccess": object(json!({
            "member_id": s(),
            "owner": { "type": "boolean" },
            "workspace": { "type": "array", "items": s() },
            "sections": { "type": "object", "additionalProperties": { "type": "array", "items": s() } },
            "collections": { "type": "object", "additionalProperties": object(json!({
                "can": { "type": "array", "items": s() },
                "fields": { "type": "object", "additionalProperties": { "enum": ["read", "write"] } },
            }), &["can", "fields"]) },
        }), &["member_id", "owner", "workspace", "sections", "collections"]),
        "AccessAll": object(json!({ "assignments": arr("Assignment"), "grants": arr("Grant"), "visibility": arr("VisibilityRule") }), &["assignments", "grants", "visibility"]),
        "OwnerInput": object(json!({ "revision": int(), "owner": s() }), &["owner"]),
        "Explained": { "anyOf": [permission.clone(), object(json!({ "record": s(), "owner": s(), "collection": permission, "owner_visible": seen, "visible": { "type": "boolean" } }), &["record", "owner", "visible"])] },
    })
}
