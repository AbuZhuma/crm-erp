"""Fill the running stand with a user, a session, an API token and two workspaces made
from the package templates, with a few records (docs/041).

Writes ~/.cache/crm-stand/env.json: the base address, the session cookie, the API token
and the workspace ids, for scenarios in stand.mjs. Run it again to get fresh workspaces.
"""

import datetime
import hashlib
import json
import os
import sqlite3
import time
import urllib.request

DIR = os.environ.get("CRM_STAND_DIR", os.path.expanduser("~/.cache/crm-stand"))
BASE = f"http://127.0.0.1:{os.environ.get('CRM_STAND_PORT', '8090')}"
USER = "AZ-STAND001"
COOKIE = "s" * 64


def sign_in():
    """The user, a server administrator, and a browser session straight in the stand
    database: no password needed."""
    now = int(time.time() * 1000)
    db = sqlite3.connect(f"{DIR}/crm.db")
    db.execute(
        # Russian: sections get their names in the user's language, and records() looks
        # them up by name.
        "INSERT OR IGNORE INTO users (public_id, username, timezone, lang, account_created_at, first_seen_at, last_login_at, is_admin)"
        " VALUES (?, 'stand', 'Asia/Bishkek', 'ru', '2026-01-01T00:00:00Z', ?, ?, 1)",
        (USER, now, now),
    )
    db.execute(
        "INSERT OR REPLACE INTO sessions (token_hash, user_id, created_at, expires_at) VALUES (?, ?, ?, ?)",
        (hashlib.sha256(COOKIE.encode()).hexdigest(), USER, now, now + 30 * 86400000),
    )
    db.commit()


def call(method, path, body=None, token=None):
    headers = {"Content-Type": "application/json", "Origin": BASE}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    else:
        headers["Cookie"] = f"crm_sid={COOKIE}"
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(f"{BASE}/api/v1{path}", method=method, data=data, headers=headers)
    with urllib.request.urlopen(req) as r:
        return json.load(r)


def records(token, ws):
    """A few records in the funding workspace, dated around today."""
    api = lambda m, p, b=None: call(m, f"/workspaces/{ws}{p}", b, token)
    names = {s["id"]: s["name"] for s in api("GET", "/sections")}
    colls = {names[c["section_id"]]: c["id"] for c in api("GET", "/collections")}
    add = lambda section, fields: api("POST", f"/collections/{colls[section]}/records", {"fields": fields})
    today = datetime.date.today()
    d = lambda n: (today + datetime.timedelta(days=n)).isoformat()
    usd = lambda a: {"amount": a, "currency": "USD"}
    p1 = add("Программы", {"title": "Emergent Ventures", "kind": "grant", "state": "preparing", "fit": "high", "priority": 1, "amount": usd("5000"), "due": d(5), "tags": ["ai", "young"]})
    p2 = add("Программы", {"title": "Thiel Fellowship", "kind": "fellowship", "state": "watch", "fit": "medium", "priority": 2, "amount": usd("200000"), "due": d(40)})
    add("Программы", {"title": "Старый конкурс", "kind": "competition", "state": "skipped", "due": d(-10)})
    add("Заявки", {"title": "EV — заявка 2027", "program": p1["id"], "state": "draft", "due": d(5), "requested": usd("5000"), "next_step": "Дописать бюджет"})
    add("Заявки", {"title": "Прошлогодняя", "program": p2["id"], "state": "rejected", "due": d(-200)})
    add("Экзамены", {"title": "IELTS Academic", "kind": "ielts", "planned_on": d(30), "due": d(9), "state": "planned", "fee": usd("250")})
    add("Документы", {"title": "Паспорт", "kind": "passport", "state": "ready", "due": d(2)})


def main():
    sign_in()
    token = call("POST", "/tokens", {"name": f"stand {int(time.time())}"})["token"]
    spaces = {}
    for key, template in [("funding", "funding.funding"), ("study", "study.prep")]:
        ws = call("POST", "/workspaces", {"name": f"Стенд: {key}", "template": template}, token)
        spaces[key] = ws["id"]
    records(token, spaces["funding"])
    env = {"base": BASE, "cookie": COOKIE, "token": token, "workspaces": spaces}
    with open(f"{DIR}/env.json", "w") as f:
        json.dump(env, f, indent=2)
    print(f"stand seeded: {', '.join(f'{k}={v}' for k, v in spaces.items())}; env in {DIR}/env.json")


if __name__ == "__main__":
    main()
