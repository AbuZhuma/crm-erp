# crm.abuzhuma.com

A CRM/ERP builder with its own accounts: anyone can run it on their own server, nothing
outside is needed (see «Installing on your own server»).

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
  auth/              who makes the request: accounts, passwords, sessions, links, API tokens
  cli.rs             commands for the server's terminal (`server account reset-link`)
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
```

## Running locally

```sh
DEV=1 BIND=127.0.0.1:8081 PUBLIC_URL=http://localhost:8081 cargo run -p server
```

Open <http://localhost:8081/auth/register>: the first account of an empty database becomes
the server administrator.

For checks in a browser there is the stand: see [tools/stand/README.md](tools/stand/README.md).

## Environment variables

| Variable | Default | Meaning |
|---|---|---|
| `PUBLIC_URL` | required | the service address, `https://crm.example.com`; links to join and to set a password are made with it |
| `TRUSTED_PROXIES` | `127.0.0.1, ::1, 172.16.0.0/12` | proxies whose `X-Forwarded-For` names the client, for the limits on signing in; addresses or networks, comma-separated |
| `DEFAULT_TIMEZONE` | `Asia/Bishkek` | time zone of new users |
| `BIND` | `0.0.0.0:8080` | address to listen on |
| `DATABASE_PATH` | `data/crm.db` | the SQLite file |
| `FILES_DIR` | `files/` next to the database | uploaded files |
| `PACKAGES_DIR` | `packages` | the packages |
| `MAX_FILE_MB` | `25` | largest uploaded file |
| `MAX_WORKSPACE_FILES_MB` | `5120` | files per workspace in total |
| `MAX_OWN_WORKSPACES` | `50` | workspaces one user may own |
| `MAX_IMPORT_MB` | `2048` | largest workspace file to load |
| `MARKET_ADMINS` | — | account IDs that administer the marketplace, comma-separated |
| `RATE_LIMIT_PER_MINUTE` | `1200` | API requests per caller (token or user) per minute |
| `STATIC_DIR` | `web` | static files |
| `DEV` | — | `1`: cookies without `Secure`, plain http allowed |
| `RUST_LOG` | `info` | log level |

## Addresses

| Address | What |
|---|---|
| `/` | home (signed-in only) |
| `/w/{workspace}` | a workspace |
| `/profile` | profile: ID, login, name, time zone, language, password, sessions, API tokens |
| `/admin/users` | accounts of the server (administrators only): create, password link, block, administrators |
| `/wiki`, `/wiki/{id}` | packages and their details |
| `/api/docs` | the API reference for the current user |
| `/api/v1/…` | the API (session cookie or `Bearer crm_…` token) |
| `/auth/login?next=`, `/auth/register` | sign-in and registration |
| `/auth/join/{code}` | an invitation link: register or sign in, and join the workspace |
| `/auth/reset/{code}` | set a new password by a one-time link |
| `/auth/logout` (POST) | sign-out |
| `/lang/{ru,en}?next=` | switch the language |
| `/healthz` | health check for Docker |

## Security

- Passwords are kept as Argon2id hashes only (10 to 200 characters). A wrong login and a
  wrong password get the same answer.
- Limits: 5 failed sign-ins per login and 30 per address in 15 minutes; 5 registrations per
  address in an hour. The address comes from `X-Forwarded-For` only behind a proxy listed in
  `TRUSTED_PROXIES`.
- Invitation (7 days) and password (24 hours) links work once; the database keeps only the
  SHA-256 of their codes.
- A password change closes the other sessions; blocking an account closes its sessions and
  stops its API tokens. What administrators do to accounts is logged.
- Session: the `crm_sid` cookie (`HttpOnly`, `SameSite=Lax`, `Secure`); the database keeps only
  the token's SHA-256.
- Requests that change data with a foreign `Origin` are rejected (including other
  subdomains).
- CSP: everything from the service's own address only, no inline scripts.

## Deployment

crm.abuzhuma.com, first time:
1. The VPS is prepared per `infra/README.md` in the abuzhuma repository.
2. On the server: `/app/crm/.env` from `deploy/env.example` (`chmod 600`).
3. Repository secrets: `SSH_HOST`, `SSH_KEY`.
4. DNS: `crm.abuzhuma.com` → the VPS.

After that, a push to `main` runs: checks → image → rollout → health check → vhost → domain
check. Rollback: put the previous tag in `IMAGE_TAG` in `/app/crm/.env`, then
`docker compose up -d`.

## Installing on your own server

One machine with Docker and a domain is enough; nothing of abuzhuma is needed.

1. The image: build it from this repository (`docker build -t crm .`), or take
   `ghcr.io/abuzhuma/crm` if it is public.
2. Take [deploy/standalone/docker-compose.yml](deploy/standalone/docker-compose.yml), set
   `PUBLIC_URL` to your address and run `docker compose up -d`. The data lives in `./data`:
   back it up.
3. Put HTTPS in front of it with your proxy (nginx, Caddy, Traefik) to `127.0.0.1:8080`,
   passing `X-Forwarded-For`. A proxy in another container comes from a Docker network, which
   the default `TRUSTED_PROXIES` already trusts.
4. Open `https://<your address>/auth/register`: the first account becomes the server
   administrator. Registration is open to anyone; the administrator can block accounts at
   `/admin/users`.
5. Forgotten passwords: an administrator gives a one-time link at `/admin/users`. If no
   administrator can sign in, run in the container
   `docker compose exec web server account reset-link <login> --admin`:
   it prints a link to set the password and makes the account an administrator.

## Checks

```sh
tools/check.sh
```

It runs `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and the
client tests, as CI does.
