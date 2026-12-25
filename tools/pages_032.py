"""docs/032 for a workspace made from study.ort_ielts before it: pages with a table lose
their charts; analytics gets pages Прогресс / ОРТ / IELTS / Время. Through the API, so
every change is in the journal; running it again changes nothing.

    CRM_TOKEN=crm_... python3 tools/pages_032.py https://crm.abuzhuma.com <workspace> [--dry-run]

The token needs write access to the workspace (Профиль → Токены API).
"""
import json, os, sys, urllib.request

BASE, WS = sys.argv[1], sys.argv[2]
DRY = "--dry-run" in sys.argv
TOKEN = os.environ["CRM_TOKEN"]

def call(method, path, body=None):
    req = urllib.request.Request(f"{BASE}/api/v1/workspaces/{WS}{path}", method=method,
        data=None if body is None else json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {TOKEN}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req) as r:
        t = r.read()
        return json.loads(t) if t else None

def items(x):
    return x if isinstance(x, list) else x.get("items", x)

sections = {s["name"]: s for s in items(call("GET", "/sections"))}
colls = items(call("GET", "/collections"))
def coll(section, schema):
    sid = sections[section]["id"]
    return next(c["id"] for c in colls if c["section_id"] == sid and c["schema"] == schema)

def pages(section):
    return items(call("GET", f"/sections/{sections[section]['id']}/pages"))

def patch(page, **change):
    print(f"  {page['name']}: {', '.join(change)}")
    if not DRY:
        call("PATCH", f"/pages/{page['id']}", {"revision": page["revision"], **change})

# 1. Pages with a table lose their widgets.
for name in ["План подготовки", "Расписание", "ОРТ", "IELTS"]:
    print(name)
    for p in pages(name):
        has_table = any("view" in b for b in p["blocks"])
        widgets = [b for b in p["blocks"] if "widget" in b]
        if has_table and widgets:
            patch(p, blocks=[b for b in p["blocks"] if "view" in b])

# 2. Analytics: Прогресс, ОРТ, IELTS, Время.
topics = coll("План подготовки", "study.topic")
sessions = coll("Расписание", "study.session")
ort_mocks, ort_mistakes = coll("ОРТ", "study.ort_mock"), coll("ОРТ", "study.mistake")
ielts_mocks, ielts_mistakes = coll("IELTS", "study.ielts_mock"), coll("IELTS", "study.mistake")
w = lambda widget, width=2, **targets: {"widget": widget, "targets": targets, "width": width}
want = {
    "Прогресс": [w("study.topics_progress", topics=topics), w("study.topic_status_share", topics=topics),
                 w("study.topic_hours_share", sessions=sessions), w("study.kind_share", sessions=sessions)],
    "ОРТ": [w("study.ort_progress", mocks=ort_mocks), w("study.ort_sections", mocks=ort_mocks),
            w("study.causes_chart", mistakes=ort_mistakes), w("study.mistake_topics_share", mistakes=ort_mistakes),
            w("study.mistakes_per_mock", mistakes=ort_mistakes, mocks=ort_mocks)],
    "IELTS": [w("study.ielts_chart", mocks=ielts_mocks), w("study.ielts_sections", mocks=ielts_mocks),
              w("study.causes_chart", mistakes=ielts_mistakes), w("study.mistake_topics_share", mistakes=ielts_mistakes)],
}
print("Аналитика")
have = {p["name"]: p for p in pages("Аналитика")}
for pos, (name, blocks) in enumerate(want.items()):
    p = have.get(name)
    if p is None:
        print(f"  {name}: new at {pos}")
        if not DRY:
            call("POST", f"/sections/{sections['Аналитика']['id']}/pages", {"name": name, "position": pos, "blocks": blocks})
    elif [(b.get("widget"), b.get("targets")) for b in p["blocks"]] != [(b["widget"], b["targets"]) for b in blocks]:
        patch(p, blocks=blocks)
print("dry run" if DRY else "done")
