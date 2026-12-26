# crm.abuzhuma.com

A CRM/ERP builder. Sign-in goes through abuzhuma.com accounts. Architecture and decisions are in
[docs/](docs/README.md) (in Russian).

## Stack

Rust (axum, tokio), SQLite (rusqlite, WAL), askama, HTML + CSS + plain JS without frameworks.
Deployment: a Docker image in GHCR, `docker compose` behind the shared edge nginx (abuzhuma
repository, `infra/`).

## Layout

```
server/src/
  main.rs            start-up
  app.rs             state, routes, layers (security headers, Origin check)
  config.rs          environment variables
  error.rs           page and API errors
  auth/              who makes the request: sessions, sign-in through abuzhuma, API tokens
  routes/            HTTP and WebSocket handlers: pages, wiki, api/
  commands/          rules, rights and the command pipeline
  db/                all SQL: connection pool, migrations, tables
  packages/          the package registry read from packages/
  fields/ views.rs metrics/ process/ rules/   field types, views, widgets, processes, rules
  wiki/              wiki pages built from the registry
  i18n/              Russian and English
server/templates/    askama: base.html (the shell) and pages
packages/            packages: schemas, templates, widgets, processes, wiki texts (TOML, Markdown)
web/                 static files: css/, js/ (ES modules), tests/, icons
tools/               check.sh, the browser stand (tools/stand), import scripts
deploy/              compose, an example .env, the edge vhost
docs/                specs, plans and stage reports
```

## Running locally

abuzhuma must be running (in its repository: `DEV=1 ADMIN_PASSWORD=... BIND=127.0.0.1:8080 cargo run -p server`).

1. In the abuzhuma admin, `/admin/services`, add a service: ID `crm`, return address
   `http://localhost:8081/auth/callback`. Copy its secret.
2. Start crm:
   ```sh
   DEV=1 BIND=127.0.0.1:8081 PUBLIC_URL=http://localhost:8081 \
   ACCOUNTS_URL=http://127.0.0.1:8080 CLIENT_SECRET=<secret> cargo run -p server
   ```
3. Open <http://localhost:8081>.

Open abuzhuma at `127.0.0.1` and crm at `localhost`: that way they get separate cookies, as
on their separate domains in production.

To check the interface without abuzhuma, use the stand: see [tools/stand/README.md](tools/stand/README.md).

## Environment variables

| Variable | Default | Meaning |
|---|---|---|
| `PUBLIC_URL` | required | the service address, `https://crm.abuzhuma.com` |
| `CLIENT_SECRET` | required | the service secret from abuzhuma `/admin/services` |
| `CLIENT_ID` | `crm` | the service ID in abuzhuma |
| `ACCOUNTS_URL` | `https://abuzhuma.com` | the accounts service |
| `DEFAULT_TIMEZONE` | `Asia/Bishkek` | time zone of new users |
| `BIND` | `0.0.0.0:8080` | address to listen on |
| `DATABASE_PATH` | `data/crm.db` | the SQLite file |
| `FILES_DIR` | `files/` next to the database | uploaded files |
| `PACKAGES_DIR` | `packages` | the packages |
| `MAX_FILE_MB` | `25` | largest uploaded file |
| `MAX_WORKSPACE_FILES_MB` | `5120` | files per workspace in total |
| `MAX_OWN_WORKSPACES` | `50` | workspaces one user may own |
| `MAX_IMPORT_MB` | `2048` | largest workspace file to load |
| `RATE_LIMIT_PER_MINUTE` | `1200` | API requests per caller (token or user) per minute |
| `STATIC_DIR` | `web` | static files |
| `DEV` | — | `1`: cookies without `Secure`, plain http allowed |
| `RUST_LOG` | `info` | log level |

## Addresses

| Address | What |
|---|---|
| `/` | home (signed-in only) |
| `/w/{workspace}` | a workspace |
| `/profile` | profile: ID, login, time zone, language, API tokens |
| `/wiki`, `/wiki/{id}` | packages and their details |
| `/api/docs` | the API reference for the current user |
| `/api/v1/…` | the API (session cookie or `Bearer crm_…` token) |
| `/auth/login?next=`, `/auth/callback` | sign-in through abuzhuma |
| `/auth/logout` (POST), `/auth/signed-out` | sign-out |
| `/lang/{ru,en}?next=` | switch the language |
| `/healthz` | health check for Docker |

## Security

- No passwords of its own; sign-in only through abuzhuma (OAuth 2.0 authorization code with
  `state` in a cookie, compared in constant time).
- Session: the `crm_sid` cookie (`HttpOnly`, `SameSite=Lax`, `Secure`); the database keeps only
  the token's SHA-256.
- Requests that change data with a foreign `Origin` are rejected (including other abuzhuma.com
  subdomains).
- CSP: everything from the service's own address only, no inline scripts.

## Deployment

First time:
1. The VPS is prepared per `infra/README.md` in the abuzhuma repository.
2. In abuzhuma `/admin/services`: service `crm`, return address `https://crm.abuzhuma.com/auth/callback`.
3. On the server: `/app/crm/.env` from `deploy/env.example` (`chmod 600`).
4. Repository secrets: `SSH_HOST`, `SSH_KEY`.
5. DNS: `crm.abuzhuma.com` → the VPS.

After that, a push to `main` runs: checks → image → rollout → health check → vhost → domain
check. Rollback: put the previous tag in `IMAGE_TAG` in `/app/crm/.env`, then
`docker compose up -d`.

## Checks

```sh
tools/check.sh
```

It runs `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and the
client tests, as CI does.
