# 009. Экосистема: вход, сквозной ID, деплой

Статус: одобрено
Дата: 2026-12-17
Часть: [003](003-overview.md). Заменяет разделы 2 и 4 из [002](002-plan.md).

## Сквозной ID

- В abuzhuma у пользователя появляется `public_id`: `AZ-` + 8 символов (Crockford base32,
  без похожих букв), например `AZ-7K3F9Q2M`. Не меняется никогда, даже при смене логина.
- Выдаётся при регистрации; существующим пользователям — миграцией (только добавление
  колонки).
- Показывается в профиле и шапке; по нему или по логину добавляют участников.

## Вход для сервисов (OAuth 2.0 authorization code)

```
1. Нет сессии в crm  → https://abuzhuma.com/oauth/authorize?client_id=crm&redirect_uri=…&state=…
2. abuzhuma: не вошёл → вход/регистрация, затем дальше; вошёл → сразу дальше
3. → https://crm.abuzhuma.com/auth/callback?code=…&state=…   (код одноразовый, 60 секунд)
4. crm (сервер→сервер): POST /api/v1/oauth/token → {public_id, username, created_at}
5. crm ставит свою сессию и открывает исходную страницу
```

- Сервисы регистрируются в админке abuzhuma (`/admin/services`): имя, разрешённые адреса
  возврата, секрет (показывается один раз). Новый сервис — без изменения кода.
- Возврат только на зарегистрированные адреса — защита от open redirect.
- Поиск пользователя для добавления в пространство: `GET /api/v1/users/lookup?q=` (по
  секрету сервиса; отдаёт только `public_id` и логин).

### Изменения в abuzhuma (только добавление)

| Что | Где |
|---|---|
| Колонка `users.public_id` + выдача при регистрации | миграция, `accounts.rs` |
| Таблицы `oauth_clients`, `oauth_codes` | новый `db/oauth.rs` |
| `/oauth/authorize` | новый `routes/oauth.rs` |
| `/api/v1/oauth/token`, `/api/v1/users/lookup` | новый `routes/api.rs` |
| `/admin/services` | админка |
| «Вход в сервис crm» на странице входа; ID на странице аккаунта | шаблоны |
| Папка `infra/` (ниже) | корень репозитория |

## Деплой на новом VPS

```
/app/edge/       nginx + certbot из abuzhuma/infra: единственный на 80/443, vhost на проект
/app/abuzhuma/   compose, .env, data/      → 127.0.0.1:18080
/app/crm/        compose, .env, data/      → 127.0.0.1:18081
```

- Одинаково для всех проектов: образ в GHCR, `deploy/docker-compose.yml`, `.env` на сервере,
  деплой из GitHub Actions по ssh, проверка здоровья, откат сменой `IMAGE_TAG`.
- `infra/` в abuzhuma: compose edge-nginx, общие сниппеты (TLS, заголовки безопасности,
  прокси, WebSocket), скрипт выпуска сертификатов, бэкапы, инструкция по новому VPS.
- Проект кладёт свой vhost в `/app/edge/conf.d`; перед перезагрузкой — `nginx -t`.
- Перенос abuzhuma: остановка → копия `data/` → запуск на новом VPS → смена DNS → сертификат.
  Старый «хранитель» vhost для `neo-edge` после переезда удаляется.
- DNS: `crm.abuzhuma.com` → новый VPS.
