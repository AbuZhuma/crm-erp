#!/usr/bin/env python3
"""Imports the ORT and IELTS study plan (study_plan.json) into a workspace made from the
"study.ort_ielts" space, through the public API (docs/029).

    CRM_TOKEN=crm_... python3 tools/study_plan_import.py \
        --base https://crm.abuzhuma.com --ws <workspace id> --plan study_plan.json

Safe to run again: records are matched by their key (topic and test code, week number,
slot title and weeks, title for the rest), only changed fields are sent, and progress
made in the CRM (a topic's status, a test's status) is kept. Topics missing from the file
go to the trash. Only the standard library is used, so the script runs anywhere.
"""

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.request
import uuid
from decimal import Decimal

SECTIONS = {
    "Математика": "ort_math",
    "Практическая грамматика": "ort_grammar",
    "Аналогии и дополнение предложений": "ort_verbal",
    "Чтение и понимание": "ort_reading",
    "Тест по госязыку": "ort_kg",
    "Grammar & Pronunciation": "ielts_grammar",
    "Vocabulary": "ielts_vocab",
    "Listening": "ielts_listening",
    "Reading": "ielts_reading",
    "Writing": "ielts_writing",
    "Speaking": "ielts_speaking",
    "Доведение до балла": "ielts_final",
    "Предметный тест: математика": "subj_math",
    "Предметный тест: физика": "subj_phys",
}
EXAMS = {"ОРТ": "ort", "IELTS": "ielts"}
PHASES = {"1": "foundation", "2": "all_topics", "3": "mocks", "4": "ort_exam", "5": "ielts_only"}
TEST_TYPES = {"полный": "full", "частичный": "partial", "раздел": "section"}
# Statuses the plan sets; any other one was set in the CRM and is progress to keep.
PLAN_STATUSES = {"todo", "reserve"}
MON_SAT = ["mon", "tue", "wed", "thu", "fri", "sat"]
PAPER = "С недели 15 — на бумаге с бланком ответов, перенос ответов входит во время теста."
CARDS = "+ карточки слов каждый день"


def slot(title, order, minutes, weeks, direction, track=None, days=None, note=None, codes=None):
    return {
        "title": title,
        "order": order,
        "minutes": minutes,
        "from_week": weeks[0],
        "to_week": weeks[1],
        "days": days or MON_SAT,
        "direction": direction,
        "track": track,
        "note": note,
        "codes": ", ".join(codes) if codes else None,
    }


# The daily template of the plan, made concrete: the verbal block split by weekday and
# the IELTS-only weeks pointed at their topics by code.
SLOTS = [
    slot("Математика ОРТ", 1, 120, (1, 14), "ort", "ort_math"),
    slot("Грамматика ОРТ", 2, 90, (1, 14), "ort", "ort_gram", ["mon", "thu"]),
    slot("Аналогии и дополнение ОРТ", 2, 90, (1, 14), "ort", "ort_verb", ["tue", "fri"]),
    slot("Чтение и понимание ОРТ", 2, 90, (1, 14), "ort", "ort_read", ["wed", "sat"]),
    slot("Госязык ОРТ", 3, 15, (1, 14), "ort", "ort_kg"),
    slot("Повторение и журнал ошибок ОРТ", 4, 15, (1, 14), "ort"),
    slot("IELTS: грамматика и лексика", 5, 60, (1, 14), "ielts", "ielts_base", note=CARDS),
    slot("IELTS: навыки", 6, 60, (1, 14), "ielts", "ielts_skill"),
    slot("ОРТ: один раздел на время", 1, 90, (15, 20), "ort", note=PAPER),
    slot("ОРТ: разбор ошибок этого раздела", 2, 60, (15, 20), "ort"),
    slot("ОРТ: слабые темы из аналитики", 3, 90, (15, 20), "ort", "repeat"),
    slot("ОРТ: аналогии, грамматика, чтение на скорость", 4, 45, (15, 20), "ort"),
    slot("Госязык ОРТ", 5, 15, (15, 20), "ort", "ort_kg"),
    slot("IELTS: навыки", 6, 60, (15, 20), "ielts", "ielts_skill", note=CARDS),
    slot(
        "IELTS: Writing с проверкой", 1, 120, (22, 26), "ielts",
        note="Каждую работу проверять по публичным критериям IELTS.",
        codes=["IS-34", "IS-35", "IS-36", "IS-37", "IS-45", "IS-46"],
    ),
    slot(
        "IELTS: Reading и Listening на время", 2, 120, (22, 26), "ielts",
        codes=["IS-10", "IS-19", "IS-20", "IS-47", "IS-48"],
    ),
    slot("IELTS: Speaking вслух с записью", 3, 60, (22, 26), "ielts", codes=["IS-49"]),
    slot("IELTS: лексика, грамматика, журнал ошибок", 4, 60, (22, 26), "ielts", codes=["IS-44"]),
]


class Api:
    def __init__(self, base, ws, token):
        self.root = base.rstrip("/") + "/api/v1"
        self.ws = f"{self.root}/workspaces/{ws}"
        self.headers = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}
        self.calls = 0

    def send(self, method, url, body=None):
        headers = dict(self.headers)
        if method != "GET":
            headers["Idempotency-Key"] = str(uuid.uuid4())
        data = json.dumps(body).encode() if body is not None else None
        for attempt in range(5):
            req = urllib.request.Request(url, data=data, method=method, headers=headers)
            try:
                self.calls += 1
                with urllib.request.urlopen(req, timeout=30) as resp:
                    raw = resp.read()
                    return json.loads(raw) if raw else None
            except urllib.error.HTTPError as e:
                if e.code in (429, 502, 503) and attempt < 4:
                    time.sleep(2**attempt)
                    continue
                detail = e.read().decode(errors="replace")
                raise SystemExit(f"{method} {url} → {e.code}: {detail}") from None
        raise SystemExit(f"{method} {url}: no answer")

    def collections(self):
        return self.send("GET", f"{self.ws}/collections")

    def records(self, coll):
        items, cursor = [], None
        while True:
            url = f"{self.ws}/collections/{coll}/records?limit=500"
            if cursor:
                url += f"&cursor={cursor}"
            page = self.send("GET", url)
            items += page["items"]
            cursor = page.get("next_cursor")
            if not cursor:
                return items

    def create(self, coll, fields):
        return self.send("POST", f"{self.ws}/collections/{coll}/records", {"fields": fields})

    def update(self, rec, fields):
        body = {"revision": rec["revision"], "fields": fields}
        return self.send("PATCH", f"{self.ws}/records/{rec['id']}", body)

    def delete(self, rec):
        return self.send("DELETE", f"{self.ws}/records/{rec['id']}", {"revision": rec["revision"]})


def same(old, new):
    """Compares a stored value with a planned one, so unchanged fields are not sent."""
    if old is None or new is None:
        return old in (None, "", []) and new in (None, "", [])
    if isinstance(new, list):
        return sorted(old) == sorted(new)
    try:
        return Decimal(str(old)) == Decimal(str(new))
    except ArithmeticError:
        return str(old) == str(new)


class Sync:
    """Upserts planned records into one collection by a key made from their fields."""

    def __init__(self, api, coll, key, dry):
        self.api, self.coll, self.key, self.dry = api, coll, key, dry
        self.existing = {key(r["fields"]): r for r in api.records(coll)}
        self.stats = {"created": 0, "updated": 0, "same": 0, "deleted": 0}

    def put(self, fields, keep=lambda old: ()):
        """`keep` names the fields whose stored value wins over the plan's."""
        rec = self.existing.get(self.key(fields))
        if rec is None:
            if not self.dry:
                fields = {k: v for k, v in fields.items() if v is not None}
                self.existing[self.key(fields)] = self.api.create(self.coll, fields)
            self.stats["created"] += 1
            return
        old = rec["fields"]
        kept = keep(old)
        changed = {k: v for k, v in fields.items() if k not in kept and not same(old.get(k), v)}
        if not changed:
            self.stats["same"] += 1
            return
        if not self.dry:
            self.existing[self.key(fields)] = self.api.update(rec, changed)
        self.stats["updated"] += 1

    def drop_missing(self, wanted):
        for k, rec in list(self.existing.items()):
            if k not in wanted:
                if not self.dry:
                    self.api.delete(rec)
                self.stats["deleted"] += 1


def topic_fields(t):
    status = "reserve" if t["status"] == "резерв" else "todo"
    brochure = t.get("in_ort_brochure")
    return {
        "code": t["id"],
        "exam": EXAMS[t["exam"]],
        "section": SECTIONS[t["section"]],
        "block": t.get("block"),
        "title": t["title"],
        "hours": str(t["hours"]),
        "priority": f"p{t['priority']}",
        "track": t["track"].lower(),
        "order": t["order"],
        "start_week": t.get("start_week"),
        "end_week": t.get("end_week"),
        "status": status,
        "mastery": t.get("mastery_criterion"),
        "youtube": t.get("youtube_query"),
        "in_brochure": None if brochure is None else ("yes" if brochure else "no"),
        "optional": bool(t.get("optional")),
    }


def keep_progress(old):
    """A status set in the CRM (doing, repeat, closed) outlives a re-import."""
    return {"status"} if old.get("status") not in PLAN_STATUSES | {None} else set()


def week_fields(plan):
    targets = {m["after_week"]: m["target"] for m in plan["ort_score_milestones"]}
    rules = "\n".join(f"{i}. {r}" for i, r in enumerate(plan["rules"], 1))
    diagnostic = plan["diagnostic"]
    weeks = [{
        "number": 0,
        "start": diagnostic["date"],
        "end": diagnostic["date"],
        "phase": "foundation",
        "daily": "Диагностика",
        "saturday": None,
        "sunday": diagnostic["task"],
        "note": "Правила плана:\n" + rules,
    }]
    for w in plan["weeks"]:
        weeks.append({
            "number": w["week"],
            "start": w["start"],
            "end": w["end"],
            "phase": PHASES[w["phase"].split(".")[0]],
            "daily": w.get("daily"),
            "saturday": w.get("saturday_test"),
            "sunday": w.get("sunday"),
        })
    for w in weeks:
        target = targets.get(w["number"])
        w["ort_target"] = target
        w["ort_goal"] = int("".join(c for c in target[:3] if c.isdigit())) if target else None
    return weeks


def test_fields(t):
    return {
        "code": t["id"],
        "title": f"{t['exam']}: {t['content']}",
        "week": t["week"],
        "date": t["date"],
        "exam": EXAMS[t["exam"]],
        "type": TEST_TYPES[t["type"]],
        "content": t["content"],
        "minutes": t.get("minutes"),
        "status": "todo",
    }


def keep_test_status(old):
    return {"status"} if old.get("status") not in ("todo", None) else set()


def milestone_kind(event):
    if event.startswith(("Контроль", "Конец плана")):
        return "approve"
    if "егистрац" in event or event.startswith("Забронировать"):
        return "close"
    return "clarify"


def milestone_fields(m):
    return {"kind": milestone_kind(m["event"]), "title": m["event"], "due": m["date"]}


EXAMS_PLANNED = [
    {
        "title": "ОРТ (ориентир)",
        "date": "2027-05-17",
        "status": "planned",
        "notes": "Дата 2027 года не подтверждена: ориентир по 2026 году (17–23 мая). "
                 "Если ЦООМО объявит другую дату — сдвинуть недели 15–26, "
                 "оставив не меньше 5 недель пробников.",
    },
    {
        "title": "IELTS",
        "date": None,
        "status": "planned",
        "notes": "Забронировать на конец июня до 1 мая, если пробник близок к нужному баллу.",
    },
]
TASKS = [
    {
        "title": "Карточки слов",
        "direction": "ielts",
        "repeat": "day",
        "plan": "В слоте «IELTS: грамматика и лексика», с недели 15 — в слоте IELTS.",
    },
    {
        "title": "Показать эссе и запись Speaking преподавателю",
        "direction": "ielts",
        "repeat": "month:1",
        "plan": "Каждую работу до этого проверять самому по публичным критериям IELTS.",
    },
]
GOALS = [{"metric": "time_per_day", "value": "6", "period": "day", "note": "6 часов в день"}]


def find(collections, schema):
    for c in collections:
        if c["schema"] == schema and not c.get("archived_at"):
            return c["id"]
    raise SystemExit(f"no collection of {schema}: make the workspace from «Подготовка: ОРТ и IELTS»")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--base", default="https://crm.abuzhuma.com")
    ap.add_argument("--ws", required=True, help="workspace id")
    ap.add_argument("--plan", required=True, help="path to study_plan.json")
    ap.add_argument("--dry-run", action="store_true", help="count changes, write nothing")
    args = ap.parse_args()
    token = os.environ.get("CRM_TOKEN")
    if not token:
        raise SystemExit("set CRM_TOKEN to an API token with write access to the workspace")
    with open(args.plan, encoding="utf-8") as f:
        plan = json.load(f)

    api = Api(args.base, args.ws, token)
    colls = api.collections()
    dry = args.dry_run
    report = {}

    topics = Sync(api, find(colls, "study.topic"), lambda f: f.get("code"), dry)
    for t in plan["topics"]:
        topics.put(topic_fields(t), keep=keep_progress)
    topics.drop_missing({t["id"] for t in plan["topics"]})
    report["topics"] = topics.stats

    weeks = Sync(api, find(colls, "study.week"), lambda f: f.get("number"), dry)
    for w in week_fields(plan):
        weeks.put(w)
    report["weeks"] = weeks.stats

    slots = Sync(api, find(colls, "study.slot"), lambda f: (f.get("title"), f.get("from_week")), dry)
    for s in SLOTS:
        slots.put(s)
    report["slots"] = slots.stats

    tests = Sync(api, find(colls, "study.test"), lambda f: f.get("code"), dry)
    for t in plan["tests"]:
        tests.put(test_fields(t), keep=keep_test_status)
    report["tests"] = tests.stats

    by_title = lambda f: f.get("title")  # noqa: E731
    simple = [
        ("milestones", "study.important", [milestone_fields(m) for m in plan["milestones"]]),
        ("exams", "study.exam", EXAMS_PLANNED),
        ("tasks", "study.task", TASKS),
    ]
    for name, schema, rows in simple:
        sync = Sync(api, find(colls, schema), by_title, dry)
        for row in rows:
            sync.put(row)
        report[name] = sync.stats

    goals = Sync(api, find(colls, "study.goal"), lambda f: (f.get("metric"), f.get("period")), dry)
    for g in GOALS:
        goals.put(g)
    report["goals"] = goals.stats

    for name, stats in report.items():
        print(f"{name:11} " + ", ".join(f"{k} {v}" for k, v in stats.items() if v))
    print(f"{api.calls} requests{' (dry run, nothing written)' if dry else ''}")


if __name__ == "__main__":
    sys.exit(main())
