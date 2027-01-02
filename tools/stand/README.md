# Стенд для проверок в браузере

Локальный сервер с отдельной базой и headless Firefox для проверки изменений интерфейса
(docs/041). Нужны только Node 24, Python 3 и Firefox. Все файлы стенда — в
`~/.cache/crm-stand`, репозиторий и /tmp не трогаются.

## Запуск

```sh
tools/stand/server.sh start     # сборка release и сервер на 127.0.0.1:8090
python3 tools/stand/seed.py     # пользователь, сессия, токен, два пространства с записями
node tools/stand/my-check.mjs   # свой сценарий (см. ниже)
tools/stand/server.sh stop
tools/stand/server.sh reset     # удалить базу и все файлы стенда
```

- `server.sh start dist` — отдать клиент из другой папки, например после `asset-strip`.
- `seed.py` пишет `~/.cache/crm-stand/env.json`: адрес, cookie сессии, API-токен и `id`
  пространств (`funding` — из шаблона «Финансирование», `study` — «Подготовка»).
- Вход без пароля: сервер в режиме `DEV=1`, сессия пользователя `AZ-STAND001` (он же
  администратор сервера) записана прямо в базу стенда. Страницы входа и регистрации
  работают как обычно: `/auth/register`, `/auth/login`.

## Сценарий проверки

```js
import { open } from "./stand.mjs";

const s = await open({ width: 1280, height: 800 });
try {
  await s.go(`/w/${s.env.workspaces.funding}`);
  await s.click(`[...document.querySelectorAll(".sidebar a")].find((a) => a.innerText.trim() === "Программы")`);
  console.log(await s.eval(`document.querySelectorAll(".table tbody tr").length`));
  console.log(await s.shot("programs"));
} finally {
  await s.done();
}
```

- `s.eval(js)` — выполнить выражение на странице и вернуть строку, число или логическое
  значение. Сложное — через `JSON.stringify`.
- `s.click(js)` — настоящий клик мышью по элементу, `s.type(text)`, `s.keys(["\uE007"])`
  (Enter), `s.browser` — полный клиент из `bidi.mjs` (перетаскивание, файлы, сочетания).
- `s.done()` печатает ошибки консоли и закрывает Firefox.
- Сценарии на одну задачу в репозиторий не кладутся: держите их во временной папке и
  импортируйте `stand.mjs` по полному пути.
