# crm.abuzhuma.com

Конструктор CRM/ERP. Вход — через аккаунты abuzhuma.com. Архитектура и решения — в [docs/](docs/README.md).

## Стек

Rust (axum, tokio), SQLite (rusqlite, WAL), askama, HTML + CSS + чистый JS без фреймворков.
Деплой: Docker-образ в GHCR, `docker compose` за общим edge-nginx (репозиторий abuzhuma, `infra/`).

## Структура

```
server/src/
  main.rs            запуск
  app.rs             состояние, маршруты, слои (заголовки безопасности, проверка Origin)
  config.rs          переменные окружения
  error.rs           ошибки страниц и API
  auth/              кто делает запрос: сессии, вход через abuzhuma, экстракторы
  db/                весь SQL: пул соединений, миграции, users, sessions
  i18n/              русский и английский
  routes/            HTTP-обработчики: auth, pages, profile, api
server/templates/    askama: base.html (оболочка), страницы
web/                 статика: css/ (tokens, base, shell, components), favicon
deploy/              compose, пример .env, vhost для edge
docs/                ТЗ, архитектура, отчёты по этапам
```

## Запуск локально

Нужна запущенная abuzhuma (в её репозитории: `DEV=1 ADMIN_PASSWORD=... BIND=127.0.0.1:8080 cargo run -p server`).

1. В админке abuzhuma `/admin/services` добавить сервис: ID `crm`, адрес возврата
   `http://localhost:8081/auth/callback`. Скопировать секрет.
2. Запустить crm:
   ```sh
   DEV=1 BIND=127.0.0.1:8081 PUBLIC_URL=http://localhost:8081 \
   ACCOUNTS_URL=http://127.0.0.1:8080 CLIENT_SECRET=<секрет> cargo run -p server
   ```
3. Открыть <http://localhost:8081>.

abuzhuma открывать по `127.0.0.1`, а crm — по `localhost`: так у них разные cookie, как в
проде на разных доменах.

## Переменные окружения

| Переменная | По умолчанию | Что это |
|---|---|---|
| `PUBLIC_URL` | обязательна | адрес сервиса, `https://crm.abuzhuma.com` |
| `CLIENT_SECRET` | обязательна | секрет сервиса из `/admin/services` abuzhuma |
| `CLIENT_ID` | `crm` | ID сервиса в abuzhuma |
| `ACCOUNTS_URL` | `https://abuzhuma.com` | сервис аккаунтов |
| `DEFAULT_TIMEZONE` | `Asia/Bishkek` | часовой пояс новых пользователей |
| `BIND` | `0.0.0.0:8080` | адрес для прослушивания |
| `DATABASE_PATH` | `data/crm.db` | файл SQLite |
| `STATIC_DIR` | `web` | статика |
| `DEV` | — | `1`: cookie без `Secure`, разрешён http |
| `RUST_LOG` | `info` | уровень логов |

## Адреса

| Адрес | Что |
|---|---|
| `/` | главная (только после входа) |
| `/profile` | профиль: ID, логин, часовой пояс, язык |
| `/auth/login?next=`, `/auth/callback` | вход через abuzhuma |
| `/auth/logout` (POST), `/auth/signed-out` | выход |
| `/lang/{ru,en}?next=` | переключение языка |
| `/api/v1/me` | текущий пользователь (JSON) |
| `/healthz` | проверка здоровья для Docker |

## Безопасность

- Своих паролей нет; вход только через abuzhuma (OAuth 2.0 authorization code + `state` в
  cookie, сверка без утечки по времени).
- Сессия: cookie `crm_sid` (`HttpOnly`, `SameSite=Lax`, `Secure`), в базе — только SHA-256 токена.
- Запросы, меняющие данные, с чужим `Origin` отклоняются (в том числе с других поддоменов abuzhuma.com).
- CSP: всё только со своего адреса, без inline-скриптов.

## Деплой

Первый раз:
1. VPS подготовлен по `infra/README.md` из репозитория abuzhuma.
2. В abuzhuma `/admin/services`: сервис `crm`, адрес возврата `https://crm.abuzhuma.com/auth/callback`.
3. На сервере: `/app/crm/.env` из `deploy/env.example` (`chmod 600`).
4. Секреты репозитория: `SSH_HOST`, `SSH_KEY`.
5. DNS: `crm.abuzhuma.com` → VPS.

Дальше — push в `main`: проверки → образ → выкладка → проверка здоровья → vhost → проверка
домена. Откат: прежний тег в `IMAGE_TAG` в `/app/crm/.env`, затем `docker compose up -d`.

## Проверки

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```
