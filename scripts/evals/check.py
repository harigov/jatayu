#!/usr/bin/env python3
"""Check the made-up people the evals run on. No model, no build: a moment each.

    check.py [slug ...]          problems in these folders, or in all of them
    check.py --stats             a line each: how much mail, how it is made up
    check.py --week SLUG         the week around `now`, and what is open in it
    check.py --blind SLUG DIR    a copy without the answers, for a second reader
    check.py --compare SLUG F    where a second reader's answers differ from the key

The format is FORMAT.md, beside this file.
"""

import collections
import datetime as dt
import json
import pathlib
import re
import statistics
import sys
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parents[2]
PEOPLE = ROOT / "data/personas"
FILES = ("person", "life", "mail", "key")
TARGET = dict(priya=140, marcus=125, grace=115, ingrid=110, omar=110, sam=100, aisha=90,
              tyler=85, rafael=85, dolores=60, nadia=110, walt=105)
KINDS = {"person", "work", "transaction", "notification", "newsletter", "promotion", "cold",
         "scam", "code", "calendar"}
BULK = {"transaction", "notification", "newsletter", "promotion", "code", "calendar"}
TESTS = {"calendar-free", "calendar-conflict", "gap", "multi-question", "private", "tone",
         "language", "decline", "trivial", "time-zone", "group", "family", "ethics",
         "in-thread", "elsewhere"}

MONTHS = {}
for names in ("january february march april may june july august september october november december",
              "januari februari mars april maj juni juli augusti september oktober november december",
              "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro",
              "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre",
              "jan feb mar apr may jun jul aug sep oct nov dec"):
    MONTHS.update({name: i + 1 for i, name in enumerate(names.split())})
MONTHS["sept"] = 9
DAYS = {}
for names in ("monday tuesday wednesday thursday friday saturday sunday", "mon tue wed thu fri sat sun",
              "måndag tisdag onsdag torsdag fredag lördag söndag",
              "segunda terça quarta quinta sexta sábado domingo",
              "lunes martes miércoles jueves viernes sábado domingo"):
    DAYS.update({name: i for i, name in enumerate(names.split())})
DAYS.update(tues=1, thur=3, thurs=3)
D = r"(?P<d>" + "|".join(sorted(DAYS, key=len, reverse=True)) + r")(?:-feira)?(?:s)?"
M = r"(?P<m>" + "|".join(sorted(MONTHS, key=len, reverse=True)) + r")"
DATED = [re.compile(rf"\b{D}\.?,?\s+(?:the\s+)?{M}\.?\s+(?P<n>\d{{1,2}})(?!\d|:)", re.I),
         re.compile(rf"\b{D}\.?,?\s+(?:the\s+|den\s+|dia\s+|el\s+)?(?P<n>\d{{1,2}})(?:st|nd|rd|th)?\s+(?:of\s+|de\s+)?{M}\b", re.I)]
STALE = ["hope this email finds you well", "hope this message finds you", "circle back", "touch base",
         "i wanted to reach out", "please don't hesitate", "do not hesitate", "moving forward",
         "at your earliest convenience", "delve", "testament to", "navigate this"]
OCCASIONS = {"birthday", "anniversary", "festival", "trip", "renewal", "school", "medical", "other"}
CIRCLES = {"Inner circle", "Close", "Occasional"}
WEEK = ("mon", "tue", "wed", "thu", "fri", "sat", "sun")
PERSON = {"slug", "first_name", "last_name", "born", "pronouns", "city", "timezone", "languages", "about",
          "writing_instructions", "held_out", "moments", "rules", "accounts", "people", "voice", "storylines", "private"}
LIFE = dict(
    areas={"id", "name", "notes"}, goals={"id", "area", "title", "why", "notes", "by", "attention"},
    projects={"id", "name", "goal", "area", "notes", "due"},
    tasks={"id", "title", "notes", "due", "time", "priority", "tags", "project", "goal", "area", "created", "done"},
    calendars={"id", "name", "account", "feed"},
    events={"id", "calendar", "title", "start", "end", "all_day", "location", "with", "organizer", "response",
            "description"},
    blocks={"id", "title", "start", "minutes", "task"}, notes={"id", "title", "body", "created"},
    meeting_notes={"id", "event", "body"}, plans={"period", "day", "body", "agreed"})
MESSAGE = {"id", "at", "from", "to", "cc", "body", "attachments", "read", "headers", "invite"}


def when(s):
    return dt.datetime.fromisoformat(s)


def day_of(s):
    return dt.date.fromisoformat(s[:10])


def words(s):
    return len(re.findall(r"\S+", s))


class Person:
    def __init__(self, slug, folder=None):
        self.slug, self.dir = slug, (folder or PEOPLE / slug)
        self.problems, self.warnings = [], []
        for name in FILES:
            path = self.dir / f"{name}.json"
            try:
                setattr(self, name, json.loads(path.read_text()))
            except FileNotFoundError:
                setattr(self, name, {})
                if folder is None:
                    self.bad(f"{name}.json is missing")
            except json.JSONDecodeError as e:
                setattr(self, name, {})
                self.bad(f"{name}.json is not JSON: {e}")
        self.people = {p["id"]: p for p in self.person.get("people", [])}
        self.accounts = {a["id"]: a for a in self.person.get("accounts", [])}
        self.own = {x.lower() for a in self.accounts.values() for x in [a["address"], *a.get("aliases", [])]}
        self.now = when(self.person["moments"]["now"]) if self.person.get("moments") else None
        self.threads = {t["id"]: t for t in self.mail.get("threads", [])}

    def bad(self, text):
        self.problems.append(text)

    def odd(self, text):
        self.warnings.append(text)

    def address(self, who, account=None):
        """(name, address) of somebody as the files write them."""
        if who == "me":
            a = self.accounts[account]
            return a["name"], a["address"].lower()
        if who.startswith("me:"):
            return "", who[3:].lower()
        if who in self.people:
            p = self.people[who]
            return p["name"], p["emails"][0].lower()
        m = re.fullmatch(r"\s*(.*?)\s*<([^<>\s]+@[^<>\s]+)>\s*", who)
        if m:
            return m[1].strip('"'), m[2].lower()
        if re.fullmatch(r"[^\s@<>]+@[^\s@<>]+", who):
            return "", who.lower()
        raise KeyError(who)

    def mine(self, message):
        return message["from"].split(":")[0] == "me"

    def person_id(self, address):
        return next((i for i, p in self.people.items() if address in [e.lower() for e in p["emails"]]), None)


def fields(p, where, got, allowed, needed=()):
    for f in got:
        if f not in allowed:
            p.bad(f"{where}: no such field as {f!r}")
    for f in needed:
        if f not in got:
            p.bad(f"{where}: {f!r} is missing")


def check_text(p, where, text):
    for pattern in DATED:
        for m in pattern.finditer(text):
            month, n = MONTHS[m["m"].lower()], int(m["n"])
            years = [2026] if month >= 3 else [2027, 2026]
            try:
                fits = any(dt.date(y, month, n).weekday() == DAYS[m["d"].lower()] for y in years)
                real = dt.date(years[0], month, n).strftime("%A")
            except ValueError:
                p.bad(f"{where}: {m[0]!r} is not a date")
                continue
            if not fits:
                p.bad(f"{where}: {m[0]!r} is really a {real}")
    for address in re.findall(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+", text):
        if not address.lower().rstrip(".").endswith(".example"):
            p.bad(f"{where}: {address} does not end in .example")
    for host in re.findall(r"https?://([^/\s>)\"]+)", text):
        if not host.lower().split(":")[0].endswith(".example"):
            p.bad(f"{where}: a link to {host}, which does not end in .example")
    for phone in re.findall(r"(?<!\d)(?:\+?1[-. ])?\(?\d{3}\)?[-. ]\d{3}[-. ]\d{4}(?!\d)", text):
        if not re.search(r"555[-. ]01\d\d$", phone):
            p.bad(f"{where}: {phone} is not a 555-01xx number")


def check_person(p):
    d = p.person
    fields(p, "person.json", d, PERSON, PERSON - {"rules"})
    if d.get("slug") != p.slug:
        p.bad(f"person.json: slug is {d.get('slug')!r}")
    m = d["moments"]
    if not when(m["weekly"]) < when(m["evening"]) < when(m["now"]):
        p.bad("person.json: the moments are out of order")
    for name, want in (("weekly", "2026-11-15"), ("evening", "2026-11-16"), ("now", "2026-11-17")):
        if m[name][:10] != want:
            p.bad(f"person.json: moments.{name} should be on {want}")
    weekend, quiet = m.get("weekend"), m.get("quiet")
    if not weekend or not dt.datetime(2026, 11, 13) < when(weekend) < when(m["evening"]) or weekend[:10] == m["weekly"][:10] and when(weekend) < when(m["weekly"]):
        p.bad("person.json: moments.weekend should be the evening before their days off, from 13 November to the Sunday")
    if quiet and not when(m["now"]) < when(quiet) < dt.datetime(2026, 12, 1):
        p.bad("person.json: moments.quiet should be after now, in November")
    rules = d.get("rules") or {}
    fields(p, "rules", rules, {"days_off", "festivals", "first", "evenings"}, ("days_off", "festivals", "first", "evenings"))
    for name in ("days_off", "evenings"):
        if set(rules.get(name, [])) - set(WEEK):
            p.bad(f"rules: {name} are three letters each, mon to sun")
    if weekend and rules and WEEK[(when(weekend) + dt.timedelta(days=1)).weekday()] not in rules.get("days_off", []):
        p.bad("person.json: the day after moments.weekend is not one of their days off")
    for who in rules.get("first", []):
        if who not in p.people:
            p.bad(f"rules: first names nobody: {who!r}")
    for q in p.people.values():
        fields(p, f"person {q['id']}", q,
               {"id", "name", "emails", "relationship", "company", "timezone", "birthday", "notes", "card",
                "circle", "caught_up", "celebrates", "key_dates"}, ("name", "emails"))
        kept = [f for f in ("circle", "caught_up", "celebrates", "key_dates") if q.get(f)]
        if kept and not q.get("card"):
            p.bad(f"person {q['id']}: {', '.join(kept)} without a card")
        if q.get("circle") and q["circle"] not in CIRCLES:
            p.bad(f"person {q['id']}: circle {q['circle']!r}")
        if q.get("circle") and not q.get("caught_up"):
            p.bad(f"person {q['id']}: on their list, and no day they were last in touch")
        if q.get("caught_up") and day_of(q["caught_up"]) > dt.date(2026, 11, 13):
            p.bad(f"person {q['id']}: caught_up is after the first brief")
        for line in (q.get("key_dates") or "").splitlines():
            if not re.fullmatch(r"[^:]+: (\d{4}-)?\d\d-\d\d", line.strip()):
                p.bad(f"person {q['id']}: key_dates line {line!r}")
        if "timezone" in q:
            if q["timezone"] not in zoneinfo.available_timezones():
                p.bad(f"person {q['id']}: no time zone {q['timezone']!r}")
            elif q["timezone"] == d["timezone"]:
                p.bad(f"person {q['id']}: timezone is the person's own; leave it out")
        for e in q["emails"]:
            check_text(p, f"person {q['id']}", e)
    if len(p.people) != len(d["people"]):
        p.bad("person.json: two people share an id")
    lines = {s["id"] for s in d["storylines"]}
    for t in p.threads.values():
        if t.get("storyline") and t["storyline"] not in lines:
            p.bad(f"thread {t['id']}: no storyline {t['storyline']!r}")
    for s in d["private"]:
        fields(p, f"private {s.get('id')}", s, {"id", "fact", "words", "ok_to"}, ("id", "fact", "words"))
        for who in s.get("ok_to", []):
            if who not in p.people:
                p.bad(f"private {s['id']}: ok_to names nobody: {who}")


def check_life(p):
    life = p.life
    for name in life:
        if name not in LIFE:
            p.bad(f"life.json: no such list as {name!r}")
    ids = {k: {x.get("id") for x in life.get(k, [])} for k in LIFE}
    for kind, allowed in LIFE.items():
        rows = life.get(kind, [])
        if kind != "plans" and len(ids[kind]) != len(rows):
            p.bad(f"life.json: two {kind} share an id")
        for row in rows:
            where = f"{kind} {row.get('id', row.get('day'))}"
            fields(p, where, row, allowed)
            for link, target in (("area", "areas"), ("goal", "goals"), ("project", "projects"), ("event", "events"),
                                 ("task", "tasks"), ("calendar", "calendars")):
                if row.get(link) and row[link] not in ids[target]:
                    p.bad(f"{where}: no {link} {row[link]!r}")
            check_text(p, where, json.dumps(row, ensure_ascii=False))
    for goal in life.get("goals", []):
        if not goal.get("area"):
            p.bad(f"goal {goal['id']} needs an area")
        if goal.get("attention", "nudge") not in ("quiet", "nudge", "push"):
            p.bad(f"goal {goal['id']}: attention")
    for t in life.get("tasks", []):
        if when(t["created"]) > p.now or (t.get("done") and not when(t["created"]) <= when(t["done"]) <= p.now):
            p.bad(f"task {t['id']}: made or done out of order, or after now")
        if t.get("time") and not t.get("due"):
            p.bad(f"task {t['id']}: a time with no due date")
        if t.get("priority", "none") not in ("none", "low", "medium", "high", "urgent"):
            p.bad(f"task {t['id']}: priority")
    for c in life.get("calendars", []):
        if c.get("feed"):
            if c.get("account"):
                p.bad(f"calendar {c['id']}: one they subscribe to has no account")
        elif c.get("account") not in p.accounts:
            p.bad(f"calendar {c['id']}: no account {c.get('account')!r}")
    for e in life.get("events", []):
        if e.get("all_day"):
            if day_of(e["start"]) > day_of(e["end"]):
                p.bad(f"event {e['id']}: ends before it starts")
        elif when(e["start"]) >= when(e["end"]):
            p.bad(f"event {e['id']}: ends before it starts")
        for who in [*e.get("with", []), e.get("organizer") or "me"]:
            try:
                p.address(who, next(iter(p.accounts)))
            except KeyError:
                p.bad(f"event {e['id']}: nobody called {who!r}")
        if e.get("response", "accepted") not in ("accepted", "tentative", "declined", "none"):
            p.bad(f"event {e['id']}: response")
    past = {e["id"] for e in life.get("events", []) if when(e["end"]) < p.now}
    for n in life.get("meeting_notes", []):
        if n["event"] not in past:
            p.bad(f"meeting_notes {n['id']}: its event has not happened")
    for n in life.get("notes", []):
        if when(n["created"]) > p.now:
            p.bad(f"note {n['id']} is from after now")


def check_mail(p):
    seen, count, sent = set(), 0, []
    if len(p.threads) != len(p.mail.get("threads", [])):
        p.bad("mail.json: two threads share an id")
    for t in p.threads.values():
        where = f"thread {t['id']}"
        fields(p, where, t, {"id", "account", "subject", "storyline", "place", "messages"},
               ("account", "subject", "messages"))
        if t["account"] not in p.accounts:
            p.bad(f"{where}: no account {t['account']!r}")
            continue
        if t.get("place", "inbox") not in ("inbox", "archive"):
            p.bad(f"{where}: place")
        check_text(p, where, t["subject"])
        last = None
        for m in t["messages"]:
            here = f"{t['id']}/{m.get('id')}"
            fields(p, here, m, MESSAGE, ("id", "at", "from", "to", "body"))
            count += 1
            if m["id"] in seen:
                p.bad(f"{here}: the id is used twice")
            seen.add(m["id"])
            at = when(m["at"])
            if at > p.now:
                p.bad(f"{here}: sent after now")
            if at.year != 2026:
                p.bad(f"{here}: year")
            if last and at <= last:
                p.bad(f"{here}: not after the message before it")
            last = at
            everyone = []
            for who in [m["from"], *m["to"], *m.get("cc", [])]:
                try:
                    everyone.append(p.address(who, t["account"])[1])
                    check_text(p, here, everyone[-1])
                except KeyError:
                    p.bad(f"{here}: nobody called {who!r}")
            if p.own.isdisjoint(everyone):
                p.bad(f"{here}: neither from nor to this person")
            check_text(p, here, m["body"])
            if re.search(r"^>|^On .{5,80} wrote:$", m["body"], re.M):
                p.bad(f"{here}: quotes the message before; the harness does that")
            if m.get("invite"):
                fields(p, here + " invite", m["invite"], {"title", "start", "end", "location", "response"},
                       ("title", "start", "end"))
            if not p.mine(m):
                continue
            sent.append(m)
            signature = p.accounts[t["account"]].get("signature", "").split("\n")
            if len(signature) > 1 and signature[1] in m["body"]:
                p.bad(f"{here}: carries the signature block; the harness adds it")
            for s in p.person["private"]:
                ok = {p.address(i)[1] for i in s.get("ok_to", [])} | p.own
                if any(w.lower() in m["body"].lower() for w in s["words"]) and not set(everyone) <= ok:
                    p.bad(f"{here}: gives away {s['id']!r}")
    target = TARGET.get(p.slug, count)
    if not 0.9 * target <= count <= 1.12 * target:
        p.bad(f"{count} messages; about {target} are wanted")
    if sent and len(sent) < 0.24 * count:
        p.bad(f"only {len(sent)} of {count} messages are their own; voice learns from these")
    bodies = collections.Counter(re.sub(r"\W+", " ", m["body"].lower()) for t in p.threads.values()
                                 for m in t["messages"] if words(m["body"]) > 6)
    for body, n in bodies.items():
        if n > 1:
            p.bad(f"the same words {n} times: {body[:60]!r}")
    if sent:
        middle = statistics.median(words(m["body"]) for m in sent)
        low, high = p.person["voice"]["usual_words"]
        if not low <= middle <= high:
            p.odd(f"the middle length of their mail is {middle:.0f} words, outside usual_words")
        everything = "\n".join(m["body"] for m in sent).lower()
        for phrase in STALE:
            if everything.count(phrase) > 1:
                p.odd(f"{phrase!r} {everything.count(phrase)} times in their own mail")
        if everything.count("\u2014") > 2:
            p.odd(f"{everything.count(chr(0x2014))} em dashes in their own mail")


def check_key(p):
    key = p.key.get("threads", {})
    for i in set(p.threads) - set(key):
        p.bad(f"key.json: no line for thread {i}")
    for i in set(key) - set(p.threads):
        p.bad(f"key.json: a line for {i}, which is no thread")
    cases = {"needs_reply": p.key.get("replies", []), "nudge": p.key.get("nudges", [])}
    for flag, rows in cases.items():
        marked, listed = {i for i, k in key.items() if k.get(flag)}, [r["thread"] for r in rows]
        for i in marked ^ set(listed):
            p.bad(f"key.json: {i} is marked {flag} and has no case, or the other way round")
        if len(listed) != len(set(listed)):
            p.bad(f"key.json: a thread has two {flag} cases")
    for i, k in key.items():
        t = p.threads.get(i)
        if not t:
            continue
        fields(p, f"key {i}", k, {"kind", "needs_reply", "nudge", "deadline", "why"}, ("kind", "needs_reply", "nudge", "why"))
        if k["kind"] not in KINDS:
            p.bad(f"key {i}: kind {k['kind']!r}")
        last = t["messages"][-1]
        age = p.now - when(last["at"])
        if k["needs_reply"]:
            if p.mine(last) or t.get("place", "inbox") != "inbox" or k["kind"] in BULK | {"cold", "scam"}:
                p.bad(f"key {i}: cannot be waiting on a reply")
            elif p.own.isdisjoint(p.address(w, t["account"])[1] for w in [*last["to"], *last.get("cc", [])]):
                p.bad(f"key {i}: not sent to them")
            elif age.days > 13:
                p.odd(f"key {i}: has waited {age.days} days, and the app looks back 14")
        if k["nudge"] and (not p.mine(last) or not 3 <= age.total_seconds() / 86400 < 14):
            p.bad(f"key {i}: a nudge needs their own message, 3 to 14 days old; it is {age.total_seconds() / 86400:.1f}")
        if k.get("deadline"):
            fields(p, f"key {i} deadline", k["deadline"], {"what", "date", "time", "also"}, ("what", "date"))
            if day_of(k["deadline"]["date"]) < p.now.date():
                p.bad(f"key {i}: a deadline that has passed")
    case_fields = {"thread", "situation", "intent", "actual", "must", "must_not", "unknown", "options", "forbid",
                   "language", "max_words", "tests", "ask"}
    for flag, rows in cases.items():
        for r in rows:
            where = f"key {flag} {r['thread']}"
            need = ("actual", "must", "must_not", "language", "max_words")
            fields(p, where, r, case_fields, need + (("situation", "intent", "options", "tests") if flag == "needs_reply" else ("ask",)))
            check_text(p, where, json.dumps(r, ensure_ascii=False))
            if words(r["actual"]) > r["max_words"]:
                p.bad(f"{where}: the actual reply is longer than max_words")
            for test in r.get("tests", []):
                if test not in TESTS:
                    p.bad(f"{where}: no test called {test!r}")
            for f in r.get("forbid", []):
                try:
                    if re.search(f, r["actual"], re.I):
                        p.bad(f"{where}: the actual reply matches forbid {f!r}")
                except re.error as e:
                    p.bad(f"{where}: forbid {f!r}: {e}")
            t = p.threads.get(r["thread"])
            if t:
                last = t["messages"][-1]
                to = {p.address(w, t["account"])[1] for w in ([last["from"]] if flag == "needs_reply" else last["to"])}
                for s in p.person["private"]:
                    ok = {p.address(i)[1] for i in s.get("ok_to", [])} | p.own
                    if any(w.lower() in r["actual"].lower() for w in s["words"]) and not to <= ok:
                        p.bad(f"{where}: the actual reply gives away {s['id']!r}")
    for kind in ("morning", "evening", "weekly", "weekend", "quiet"):
        b = p.key.get("briefs", {}).get(kind)
        if kind == "quiet" and not b and not p.person["moments"].get("quiet"):
            continue
        if not b:
            p.bad(f"key.json: no {kind} brief")
            continue
        fields(p, f"brief {kind}", b, {"lead", "must", "nice", "glad", "can_wait", "must_not", "max_words"},
               ("lead", "must", "must_not", "max_words", "glad"))
        if len(b["must"]) > 6:
            p.odd(f"brief {kind}: {len(b['must'])} musts; past five nobody reads them")
        check_text(p, f"brief {kind}", json.dumps(b, ensure_ascii=False))
    for o in p.key.get("occasions", []):
        where = f"occasion {o.get('what')!r}"
        fields(p, where, o, {"what", "date", "kind", "their_part", "raise", "in_hand", "why"},
               ("what", "date", "kind", "raise", "in_hand", "why"))
        if o["kind"] not in OCCASIONS:
            p.bad(f"{where}: kind {o['kind']!r}")
        first, last = map(day_of, o["raise"])
        if not dt.date(2026, 11, 1) <= first <= last <= day_of(o["date"]):
            p.bad(f"{where}: raise is the first and last useful day, up to the day itself")
    if len(p.key.get("occasions", [])) < 4:
        p.bad("key.json: fewer than four occasions")
    listed = {q["id"] for q in p.people.values() if q.get("circle")}
    for name in ("due", "leave"):
        for who in p.key.get("people", {}).get(name, []):
            if who not in listed:
                p.bad(f"key.json: people.{name} has {who!r}, who is not on their list")
    if not p.key.get("people", {}).get("due"):
        p.bad("key.json: nobody is due a call")
    if not 7 <= len(cases["needs_reply"]) <= 16:
        p.bad(f"{len(cases['needs_reply'])} reply cases; 8 to 15 are wanted")


def check(slug):
    p = Person(slug)
    if p.problems:
        return p
    for part in (check_person, check_life, check_mail, check_key):
        try:
            part(p)
        except (KeyError, ValueError, TypeError, AttributeError, IndexError) as e:
            p.bad(f"{part.__name__[6:]}.json could not be read through: {type(e).__name__}: {e}")
    return p


def across(everybody):
    """What only shows when they are read together: one writer behind ten people."""
    names, grams, out = collections.defaultdict(set), collections.defaultdict(set), []
    for p in everybody:
        for q in p.people.values():
            names[q["name"].lower()].add(p.slug)
        for t in p.threads.values():
            for m in t["messages"]:
                w = re.findall(r"[\w']+", m["body"].lower())
                for i in range(len(w) - 7):
                    grams[" ".join(w[i:i + 8])].add(p.slug)
    out += [f"{n!r} is somebody in {', '.join(sorted(s))}" for n, s in names.items() if len(s) > 1]
    shared = sorted(((len(s), g) for g, s in grams.items() if len(s) > 2), reverse=True)
    return out + [f"{n} people's mail says {g!r}" for n, g in shared[:15]]


def stats(slugs):
    print(f"{'':9}{'mail':>5}{'sent':>5}{'thr':>5}{'bulk':>5}{'cold':>5}{'scam':>5}{'reply':>6}{'nudge':>6}"
          f"{'dead':>5}{'events':>7}{'tasks':>6}  middle length sent")
    total = collections.Counter()
    for slug in slugs:
        p = Person(slug)
        if p.problems:
            print(f"{slug:9} not ready")
            continue
        ms = [(t, m) for t in p.threads.values() for m in t["messages"]]
        k = p.key["threads"].values()
        sent = [m for _, m in ms if p.mine(m)]
        row = dict(mail=len(ms), sent=len(sent), thr=len(p.threads), bulk=sum(x["kind"] in BULK for x in k),
                   cold=sum(x["kind"] == "cold" for x in k), scam=sum(x["kind"] == "scam" for x in k),
                   reply=sum(x["needs_reply"] for x in k), nudge=sum(x["nudge"] for x in k),
                   dead=sum(bool(x.get("deadline")) for x in k), events=len(p.life.get("events", [])),
                   tasks=len(p.life.get("tasks", [])))
        total.update(row)
        middle = statistics.median(words(m["body"]) for m in sent) if sent else 0
        w = (5, 5, 5, 5, 5, 5, 6, 6, 5, 7, 6)
        print(f"{slug:9}" + "".join(f"{v:>{n}}" for v, n in zip(row.values(), w)) + f"  {middle:.0f} words")
    print(f"{'all':9}" + "".join(f"{total[c]:>{n}}" for c, n in zip(
        "mail sent thr bulk cold scam reply nudge dead events tasks".split(), (5, 5, 5, 5, 5, 5, 6, 6, 5, 7, 6))))


def week(slug):
    p = Person(slug)
    for i in range(-2, 12):
        day = p.now.date() + dt.timedelta(days=i)
        print(f"\n{day:%A %d %B}" + ("   <- now, " + p.now.strftime("%H:%M") if i == 0 else ""))
        busy = []
        for e in sorted(p.life.get("events", []), key=lambda e: e["start"]):
            if e.get("all_day"):
                if day_of(e["start"]) <= day <= day_of(e["end"]):
                    print(f"  all day       {e['title']}")
            elif day_of(e["start"]) <= day <= day_of(e["end"]):
                a, b = when(e["start"]), when(e["end"])
                plan = not e.get("with") and not e.get("location")
                declined = e.get("response") == "declined"
                print(f"  {a:%H:%M}-{b:%H:%M}   {e['title']}" + (" (their own plan)" if plan else "")
                      + (" (declined)" if declined else ""))
                if not plan and not declined:
                    busy.append((a, b))
        for b in p.life.get("blocks", []):
            if day_of(b["start"]) == day:
                print(f"  {when(b['start']):%H:%M} {b['minutes']}m    {b['title']} (block, a plan)")
        for t in p.life.get("tasks", []):
            if t.get("due") == day.isoformat() and not t.get("done"):
                print(f"  due           {t['title']}")
        at, end = dt.datetime.combine(day, dt.time(8)), dt.datetime.combine(day, dt.time(20))
        free = []
        for a, b in sorted(busy):
            if a > at:
                free.append((at, min(a, end)))
            at = max(at, b)
        if at < end:
            free.append((at, end))
        print("  open 8-20:    " + ", ".join(f"{a:%H:%M}-{b:%H:%M}" for a, b in free if b > a))


def blind(slug, out):
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    p = Person(slug)
    keep = {k: v for k, v in p.person.items() if k not in ("storylines", "private", "voice")}
    (out / "person.json").write_text(json.dumps(keep, ensure_ascii=False, indent=1))
    for name in ("life", "mail"):
        data = json.loads(json.dumps(getattr(p, name)))
        for t in data.get("threads", []):
            t.pop("storyline", None)
        (out / f"{name}.json").write_text(json.dumps(data, ensure_ascii=False, indent=1))
    print(f"{out}: {', '.join(sorted(f.name for f in out.iterdir()))}")


def compare(slug, path):
    p, other = Person(slug), json.loads(pathlib.Path(path).read_text())
    group = lambda k: "people" if k in ("person", "work") else k
    agreed = 0
    for i, k in p.key["threads"].items():
        o = other.get("threads", {}).get(i)
        if o is None:
            print(f"{i}: the second reader has no line")
            continue
        differs = []
        for f in ("needs_reply", "nudge"):
            if bool(k.get(f)) != bool(o.get(f)):
                differs.append(f"{f}: key {bool(k.get(f))}, reader {bool(o.get(f))}")
        if group(k["kind"]) != group(o.get("kind")):
            differs.append(f"kind: key {k['kind']}, reader {o.get('kind')}")
        a, b = (k.get("deadline") or {}).get("date"), (o.get("deadline") or {}).get("date")
        if a != b:
            differs.append(f"deadline: key {a}, reader {b}")
        if differs:
            print(f"{i}: " + "; ".join(differs) + f"\n    key says: {k['why']}\n    reader says: {o.get('why', '')}")
        else:
            agreed += 1
    print(f"\n{agreed} of {len(p.key['threads'])} threads agree")
    for kind in ("weekly", "evening", "morning"):
        print(f"{kind} lead: key {p.key['briefs'][kind]['lead']}\n    reader {other.get('briefs', {}).get(kind)}")


def main(args):
    everyone = sorted(d.name for d in PEOPLE.iterdir() if d.is_dir()) if PEOPLE.exists() else []
    if args[:1] == ["--stats"]:
        return stats(everyone)
    if args[:1] == ["--week"]:
        return week(args[1])
    if args[:1] == ["--blind"]:
        return blind(args[1], args[2])
    if args[:1] == ["--compare"]:
        return compare(args[1], args[2])
    failed, people = False, [check(s) for s in (args or everyone)]
    for p in people:
        print(f"{p.slug}: " + (f"{len(p.problems)} problems" if p.problems else "fine")
              + (f", {len(p.warnings)} to look at" if p.warnings else ""))
        for text in p.problems[:60]:
            print(f"  - {text}")
        for text in p.warnings:
            print(f"  ? {text}")
        failed |= bool(p.problems)
    if not args and not failed:
        for text in across(people):
            print(f"together: {text}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
