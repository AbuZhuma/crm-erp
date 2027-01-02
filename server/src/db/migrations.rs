//! Schema changes, applied in order at start. The database remembers how many were applied
//! (`PRAGMA user_version`). Rules:
//! - never edit or reorder a migration that has been deployed; add a new one;
//! - each migration runs in its own transaction, together with the version bump;
//! - SQL where it can be; code (`CODE`) only where a step depends on what is there, such
//!   as a column of a package table that a database may not have.

use anyhow::{bail, Context, Result};
use rusqlite::{Connection, Transaction};

#[path = "migrations_code.rs"]
mod code;

/// Index + 1 is the schema version after the migration.
const MIGRATIONS: &[&str] = &[
    // 1: accounts known to this service and their browser sessions.
    "CREATE TABLE users (
         public_id TEXT PRIMARY KEY,           -- U-XXXXXXXX; AZ-XXXXXXXX from before docs/051
         username TEXT NOT NULL,               -- the login (docs/051)
         timezone TEXT NOT NULL,               -- IANA name
         lang TEXT,                            -- NULL: chosen by the browser
         account_created_at TEXT NOT NULL,     -- when the account was made
         first_seen_at INTEGER NOT NULL,       -- ms UTC
         last_login_at INTEGER NOT NULL
     ) STRICT;
     CREATE TABLE sessions (
         token_hash TEXT PRIMARY KEY,          -- SHA-256 of the cookie token
         user_id TEXT NOT NULL REFERENCES users(public_id) ON DELETE CASCADE,
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX sessions_user ON sessions(user_id);
     CREATE INDEX sessions_expiry ON sessions(expires_at);",
    // 2: the data core (docs/011): workspaces and their structure, the change journal,
    // command keys, API tokens and the record of schema tables.
    "CREATE TABLE workspaces (
         id TEXT PRIMARY KEY,                  -- UUIDv7, like every ID below
         name TEXT NOT NULL,
         owner_user_id TEXT NOT NULL REFERENCES users(public_id),
         revision INTEGER NOT NULL,
         last_seq INTEGER NOT NULL DEFAULT 0,  -- last journal number of this workspace
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX workspaces_owner ON workspaces(owner_user_id);
     CREATE TABLE members (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         user_id TEXT NOT NULL REFERENCES users(public_id),
         status TEXT NOT NULL,                 -- active
         joined_at INTEGER NOT NULL,
         UNIQUE (workspace_id, user_id)
     ) STRICT;
     CREATE INDEX members_user ON members(user_id);
     CREATE TABLE sections (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         parent_id TEXT REFERENCES sections(id),
         name TEXT NOT NULL,
         position INTEGER NOT NULL,            -- 0.. among siblings
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX sections_tree ON sections(workspace_id, parent_id, position);
     CREATE TABLE collections (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         section_id TEXT NOT NULL REFERENCES sections(id),
         schema_id TEXT NOT NULL,              -- package schema, e.g. notes.note
         name TEXT NOT NULL,
         position INTEGER NOT NULL,            -- 0.. within the section
         fields TEXT NOT NULL DEFAULT '[]',    -- user fields (JSON), values live in `extra`
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX collections_section ON collections(section_id, position);
     CREATE INDEX collections_workspace ON collections(workspace_id);
     -- Which collection a record ID belongs to: records live in one table per schema.
     CREATE TABLE record_index (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         collection_id TEXT NOT NULL REFERENCES collections(id)
     ) STRICT, WITHOUT ROWID;
     CREATE TABLE changes (
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         seq INTEGER NOT NULL,                 -- 1, 2, 3, ... without gaps
         entity TEXT NOT NULL,                 -- workspace / section / collection / record
         entity_id TEXT NOT NULL,
         collection_id TEXT,                   -- for records and user fields
         op TEXT NOT NULL,                     -- create / update / delete / restore / archive / ...
         before TEXT,                          -- JSON, changed values only
         after TEXT,
         actor_member_id TEXT NOT NULL REFERENCES members(id),
         via TEXT NOT NULL,                    -- ui / api
         command_id TEXT,
         at INTEGER NOT NULL,
         PRIMARY KEY (workspace_id, seq)
     ) STRICT, WITHOUT ROWID;
     CREATE INDEX changes_entity ON changes(entity_id, seq);
     -- Idempotency: the answer to a command, kept for a week, per user and key.
     CREATE TABLE commands (
         user_id TEXT NOT NULL,
         command_id TEXT NOT NULL,
         request_hash TEXT NOT NULL,
         status INTEGER NOT NULL,
         response TEXT NOT NULL,
         at INTEGER NOT NULL,
         PRIMARY KEY (user_id, command_id)
     ) STRICT, WITHOUT ROWID;
     CREATE INDEX commands_at ON commands(at);
     CREATE TABLE api_tokens (
         id TEXT PRIMARY KEY,
         user_id TEXT NOT NULL REFERENCES users(public_id),
         name TEXT NOT NULL,
         token_hash TEXT NOT NULL UNIQUE,      -- SHA-256 of the token
         read_only INTEGER NOT NULL,
         workspaces TEXT,                      -- JSON list of workspace IDs; NULL: all
         created_at INTEGER NOT NULL,
         expires_at INTEGER,
         last_used_at INTEGER,
         revoked_at INTEGER
     ) STRICT;
     CREATE INDEX api_tokens_user ON api_tokens(user_id);
     -- Tables made from package schemas, as last synced (db/schema_sync.rs).
     CREATE TABLE schema_tables (
         schema_id TEXT PRIMARY KEY,
         table_name TEXT NOT NULL UNIQUE,
         columns TEXT NOT NULL,                -- JSON
         indexes TEXT NOT NULL,                -- JSON list of indexed field IDs
         synced_at INTEGER NOT NULL
     ) STRICT;",
    // 3: access (docs/013): invitations, positions, roles, grants and visibility rules.
    // Subjects, objects and targets are short strings: `member:<id>`, `position:<id>`,
    // `workspace`, `section:<id>`, `collection:<id>`, `field:<collection>:<field>`,
    // `subtree:<position>`.
    "ALTER TABLE workspaces ADD COLUMN access_version INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE members ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
     ALTER TABLE members ADD COLUMN invited_by TEXT REFERENCES members(id);
     ALTER TABLE members ADD COLUMN invited_at INTEGER;
     ALTER TABLE members ADD COLUMN left_at INTEGER;
     -- status: active, invited, declined, revoked, left, removed
     CREATE INDEX members_workspace ON members(workspace_id, status);
     CREATE TABLE positions (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         parent_id TEXT REFERENCES positions(id),
         name TEXT NOT NULL,
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX positions_workspace ON positions(workspace_id, parent_id);
     CREATE TABLE member_positions (
         member_id TEXT NOT NULL REFERENCES members(id),
         position_id TEXT NOT NULL REFERENCES positions(id),
         PRIMARY KEY (member_id, position_id)
     ) STRICT, WITHOUT ROWID;
     CREATE INDEX member_positions_position ON member_positions(position_id);
     -- Roles made in a workspace; roles from packages live in the packages.
     CREATE TABLE roles (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         name TEXT NOT NULL,
         permissions TEXT NOT NULL,            -- JSON list of atoms
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX roles_workspace ON roles(workspace_id);
     CREATE TABLE role_assignments (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         role_id TEXT NOT NULL,                -- core.viewer or a role of this workspace
         subject TEXT NOT NULL,
         scope TEXT NOT NULL,
         created_at INTEGER NOT NULL,
         UNIQUE (workspace_id, role_id, subject, scope)
     ) STRICT;
     CREATE TABLE grants (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         subject TEXT NOT NULL,
         permission TEXT NOT NULL,
         scope TEXT NOT NULL,
         effect TEXT NOT NULL,                 -- allow / deny
         created_at INTEGER NOT NULL,
         UNIQUE (workspace_id, subject, permission, scope)
     ) STRICT;
     CREATE TABLE visibility_rules (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         subject TEXT NOT NULL,
         target TEXT NOT NULL,
         effect TEXT NOT NULL,                 -- allow (see) / deny (hide)
         created_at INTEGER NOT NULL,
         UNIQUE (workspace_id, subject, target)
     ) STRICT;",
    // 4: section pages with view blocks, own forms of collections, the template a section
    // was made from (docs/015).
    "CREATE TABLE pages (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         section_id TEXT NOT NULL REFERENCES sections(id),
         name TEXT NOT NULL,
         position INTEGER NOT NULL,
         blocks TEXT NOT NULL,                 -- JSON list of blocks, checked by the server
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX pages_section ON pages(section_id, position);
     CREATE INDEX pages_workspace ON pages(workspace_id);
     CREATE TABLE forms (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         collection_id TEXT NOT NULL REFERENCES collections(id),
         name TEXT NOT NULL,
         layout TEXT NOT NULL,                 -- JSON list of field groups
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX forms_collection ON forms(collection_id);
     CREATE INDEX forms_workspace ON forms(workspace_id);
     ALTER TABLE sections ADD COLUMN template_id TEXT;",
    // 5: processes attached to collections, and details of a change (docs/021).
    "ALTER TABLE collections ADD COLUMN processes TEXT NOT NULL DEFAULT '[]';
     ALTER TABLE changes ADD COLUMN meta TEXT;",
    // 6: rules turned on in sections, their last runs, the queue of timed jobs, and how
    // far the rule runner has read each journal (docs/021).
    "CREATE TABLE rules (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         section_id TEXT NOT NULL REFERENCES sections(id),
         rule TEXT NOT NULL,                   -- package rule, e.g. requests.paid
         targets TEXT NOT NULL,                -- JSON {target key: collection ID}
         timezone TEXT NOT NULL,               -- IANA name: schedules and @today
         enabled INTEGER NOT NULL,             -- 0 or 1
         enabled_by TEXT NOT NULL,             -- member it acts as: who turned it on last
         enabled_at INTEGER NOT NULL,
         start_seq INTEGER NOT NULL,           -- changes up to this one came before it
         stopped TEXT,                         -- JSON {code, message}: why it stopped itself
         revision INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         UNIQUE (section_id, rule)
     ) STRICT;
     CREATE INDEX rules_workspace ON rules(workspace_id);
     CREATE TABLE rule_runs (
         id INTEGER PRIMARY KEY,
         rule_id TEXT NOT NULL REFERENCES rules(id),
         at INTEGER NOT NULL,
         cause_seq INTEGER,                    -- the change that set it off; none on schedule
         status TEXT NOT NULL,                 -- done, failed, waiting, skipped
         code TEXT,
         message TEXT,
         made TEXT NOT NULL DEFAULT '[]'       -- JSON seqs of the changes it made
     ) STRICT;
     CREATE INDEX rule_runs_rule ON rule_runs(rule_id, id);
     CREATE TABLE jobs (
         id INTEGER PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         kind TEXT NOT NULL,                   -- schedule, step, retry
         key TEXT NOT NULL UNIQUE,             -- what it is for: one job per key
         due_at INTEGER NOT NULL,
         payload TEXT NOT NULL,                -- JSON
         attempts INTEGER NOT NULL DEFAULT 0,
         created_at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX jobs_due ON jobs(due_at);
     ALTER TABLE workspaces ADD COLUMN rules_seq INTEGER NOT NULL DEFAULT 0;",
    // 7: actions attached to collections, with the tables their targets are bound to
    // (docs/023).
    "ALTER TABLE collections ADD COLUMN actions TEXT NOT NULL DEFAULT '[]';",
    // 8: the last change of a collection, which counted metrics are kept by (docs/023).
    "CREATE INDEX changes_collection ON changes(collection_id, seq) WHERE collection_id IS NOT NULL;",
    // 9: running stopwatches (docs/027): one per member and workspace; the time goes to a
    // table of sessions when it stops.
    "CREATE TABLE stopwatches (
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         member_id TEXT NOT NULL REFERENCES members(id),
         user_id TEXT NOT NULL REFERENCES users(public_id),
         collection_id TEXT NOT NULL REFERENCES collections(id), -- where the session goes
         task_id TEXT,                         -- the task timed, if any
         fields TEXT NOT NULL DEFAULT '{}',    -- JSON: values for the session (a note, a direction)
         started_at INTEGER NOT NULL,          -- ms UTC
         revision INTEGER NOT NULL,
         PRIMARY KEY (workspace_id, member_id)
     ) STRICT;
     CREATE INDEX stopwatches_user ON stopwatches(user_id);",
    // 10, 11: code, see `CODE`.
    "",
    "",
    // 12: code, see `CODE`.
    "",
    // 13: uploaded files (docs/034). A file is uploaded first and attached to a record's
    // field when the record is saved; removed from the field it is marked deleted, so the
    // record's history can bring it back. The bytes are on disk, not here.
    "CREATE TABLE files (
         id TEXT PRIMARY KEY,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         name TEXT NOT NULL,
         type TEXT NOT NULL,                   -- told by the first bytes
         size INTEGER NOT NULL,                -- bytes
         sha256 TEXT NOT NULL,
         uploaded_by TEXT NOT NULL REFERENCES members(id),
         created_at INTEGER NOT NULL,
         collection_id TEXT,                   -- where it is attached; NULL until saved
         record_id TEXT,
         field TEXT,                           -- `fields.<id>` or `extra.<id>`
         deleted_at INTEGER
     ) STRICT;
     CREATE INDEX files_workspace ON files(workspace_id);
     CREATE INDEX files_record ON files(record_id) WHERE record_id IS NOT NULL;
     CREATE INDEX files_unattached ON files(created_at) WHERE record_id IS NULL;",
    // 14: categories of sections (docs/053): a top-level heading of the side panel that
    // only holds sections.
    "ALTER TABLE sections ADD COLUMN kind TEXT NOT NULL DEFAULT 'section';",
    // 15: own tables (docs/056): the structure made in the interface, as JSON
    // `{fields, removed, next}`; NULL for a collection of a package schema.
    "ALTER TABLE collections ADD COLUMN own TEXT;",
    // 16: own rules (docs/058): the definition, as the JSON of a rule file `{file, def}`;
    // NULL for a rule of a package.
    "ALTER TABLE rules ADD COLUMN def TEXT;",
    // 17: the marketplace (docs/072): directions, builds with their versions, who may
    // publish, what was installed where, and each account's collection. A build's content
    // is a structure without records, as a workspace file keeps it.
    "CREATE TABLE market_categories (
         id TEXT PRIMARY KEY,
         slug TEXT NOT NULL UNIQUE,
         title TEXT NOT NULL,                  -- JSON {ru, en}
         position INTEGER NOT NULL,
         created_at INTEGER NOT NULL,
         archived_at INTEGER
     ) STRICT;
     CREATE TABLE market_builds (
         id TEXT PRIMARY KEY,
         kind TEXT NOT NULL,                   -- space, section, blocks
         category_id TEXT REFERENCES market_categories(id),
         title TEXT NOT NULL,                  -- JSON {ru, en}
         description TEXT NOT NULL,            -- JSON {ru, en}, markdown
         content TEXT NOT NULL,                -- JSON: the draft, published as a version
         format INTEGER NOT NULL,              -- version of the content's format
         preview TEXT NOT NULL,                -- JSON summary for cards and search
         author_user_id TEXT REFERENCES users(public_id), -- NULL: of the system
         status TEXT NOT NULL,                 -- draft, published, hidden
         version INTEGER NOT NULL DEFAULT 0,   -- last published; 0 before the first
         created_at INTEGER NOT NULL,
         updated_at INTEGER NOT NULL,
         published_at INTEGER,
         archived_at INTEGER
     ) STRICT;
     CREATE INDEX market_builds_status ON market_builds(status, category_id);
     CREATE INDEX market_builds_author ON market_builds(author_user_id);
     CREATE TABLE market_build_versions (
         build_id TEXT NOT NULL REFERENCES market_builds(id),
         version INTEGER NOT NULL,
         content TEXT NOT NULL,
         preview TEXT NOT NULL,
         created_by TEXT NOT NULL REFERENCES users(public_id),
         created_at INTEGER NOT NULL,
         PRIMARY KEY (build_id, version)
     ) STRICT;
     CREATE TABLE market_build_parts (
         build_id TEXT NOT NULL REFERENCES market_builds(id),
         part_id TEXT NOT NULL REFERENCES market_builds(id),
         position INTEGER NOT NULL,
         PRIMARY KEY (build_id, part_id)
     ) STRICT;
     CREATE TABLE market_publishers (
         user_id TEXT PRIMARY KEY REFERENCES users(public_id),
         granted_by TEXT NOT NULL,
         granted_at INTEGER NOT NULL
     ) STRICT;
     CREATE TABLE market_installs (
         id TEXT PRIMARY KEY,
         build_id TEXT NOT NULL REFERENCES market_builds(id),
         version INTEGER NOT NULL,
         workspace_id TEXT NOT NULL REFERENCES workspaces(id),
         section_id TEXT,
         installed_by TEXT NOT NULL REFERENCES users(public_id),
         installed_at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX market_installs_build ON market_installs(build_id);
     CREATE TABLE market_collection (
         user_id TEXT NOT NULL REFERENCES users(public_id),
         build_id TEXT NOT NULL REFERENCES market_builds(id),
         added_at INTEGER NOT NULL,
         PRIMARY KEY (user_id, build_id)
     ) STRICT;
     INSERT INTO market_categories (id, slug, title, position, created_at) VALUES
         ('01a2c000-0000-7000-8000-000000000001', 'education', '{\"ru\":\"Образование\",\"en\":\"Education\"}', 0, 0),
         ('01a2c000-0000-7000-8000-000000000002', 'finance', '{\"ru\":\"Финансы\",\"en\":\"Finance\"}', 1, 0),
         ('01a2c000-0000-7000-8000-000000000003', 'work', '{\"ru\":\"Работа\",\"en\":\"Work\"}', 2, 0),
         ('01a2c000-0000-7000-8000-000000000004', 'personal', '{\"ru\":\"Личное\",\"en\":\"Personal\"}', 3, 0);",
    // 18: a stopwatch pauses (docs/083): since when it is paused, and the time it was
    // paused before, which the session does not count.
    "ALTER TABLE stopwatches ADD COLUMN paused_at INTEGER;
     ALTER TABLE stopwatches ADD COLUMN paused_ms INTEGER NOT NULL DEFAULT 0;",
    // 19: own accounts (docs/051). `username` is the login; accounts that came from
    // abuzhuma keep theirs and have no password until a reset link sets one.
    "ALTER TABLE users ADD COLUMN display_name TEXT;
     ALTER TABLE users ADD COLUMN password_hash TEXT;      -- Argon2id PHC string
     ALTER TABLE users ADD COLUMN is_admin INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE users ADD COLUMN blocked_at INTEGER;
     ALTER TABLE users ADD COLUMN password_changed_at INTEGER;
     CREATE UNIQUE INDEX users_login ON users(lower(username));
     -- One-time links: an invitation into a workspace, or a new password.
     CREATE TABLE auth_links (
         id TEXT PRIMARY KEY,
         code_hash TEXT NOT NULL UNIQUE,       -- SHA-256 of the code in the link
         kind TEXT NOT NULL,                   -- invite | reset
         user_id TEXT REFERENCES users(public_id),         -- reset: whose password
         workspace_id TEXT REFERENCES workspaces(id),      -- invite: where to
         roles TEXT NOT NULL DEFAULT '[]',     -- invite: JSON list of role IDs
         positions TEXT NOT NULL DEFAULT '[]', -- invite: JSON list of position IDs
         created_by TEXT,                      -- user ID; NULL: the server's command line
         created_at INTEGER NOT NULL,
         expires_at INTEGER NOT NULL,
         used_at INTEGER,
         used_by TEXT,
         revoked_at INTEGER
     ) STRICT;
     CREATE INDEX auth_links_workspace ON auth_links(workspace_id) WHERE workspace_id IS NOT NULL;
     CREATE INDEX auth_links_user ON auth_links(user_id) WHERE user_id IS NOT NULL;
     -- Failed sign-ins and registrations, for the limits; old rows are dropped.
     CREATE TABLE login_attempts (
         key TEXT NOT NULL,                    -- login:<login>, ip:<address>, register:<address>
         at INTEGER NOT NULL
     ) STRICT;
     CREATE INDEX login_attempts_key ON login_attempts(key, at);
     CREATE INDEX login_attempts_at ON login_attempts(at);
     -- What server administrators did to accounts.
     CREATE TABLE admin_log (
         id INTEGER PRIMARY KEY,
         at INTEGER NOT NULL,
         admin_id TEXT,                        -- NULL: the server's command line
         action TEXT NOT NULL,
         target_id TEXT NOT NULL
     ) STRICT;",
];

/// A migration written in code.
type Step = fn(&Transaction) -> Result<()>;

/// Migrations written in code, by version; their SQL above is empty.
const CODE: &[(usize, Step)] = &[
    (10, code::drop_report_minutes),
    (11, code::pickers),
    (12, code::mistake_types),
];

pub fn run(conn: &mut Connection) -> Result<()> {
    let applied: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let applied = usize::try_from(applied).context("negative schema version")?;
    if applied > MIGRATIONS.len() {
        bail!(
            "database schema version {applied} is newer than this build ({})",
            MIGRATIONS.len()
        );
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(applied) {
        let version = i64::try_from(index + 1)?;
        let tx = conn.transaction()?;
        match CODE.iter().find(|(v, _)| *v == index + 1) {
            Some((_, step)) => step(&tx),
            None => tx.execute_batch(sql).map_err(Into::into),
        }
        .with_context(|| format!("migration {version}"))?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!("database migrated to version {version}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_apply_once() {
        let db = crate::db::test_db("migrations");
        drop(db);
        // Reopening the same file must not apply anything twice.
        let dir = std::env::temp_dir().join(format!("crm-test-migrations-{}", std::process::id()));
        crate::db::Db::open(&dir.join("crm.db")).expect("reopen");
    }
}
