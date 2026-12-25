#!/usr/bin/env python3
"""The lessons' narration, in Jatayu's voice from the launch film.

    node scripts/lessons.mjs script mail       # first: what is to be said
    python3 scripts/lesson-audio.py mail ...   # then: say it

A lesson is read in one go, so it sounds like one person talking, and cut into
its beats at the pauses. Each beat is checked word for word by the local speech
model; one that came out wrong is read again by itself. What is written:

    public/lessons/<id>/vo/<beat>.wav     (not in git; made again from the cache)
    lessons/audio/<id>.json               when each word is said (in git)

A beat with `quotes: 'sam'` has its quoted sentences said by Sam, in the film's
voice for them: a lesson about talking to Jatayu should have somebody talk.

Every reading is kept in ~/.cache/jatayu-launch/audio, so a second run spends
nothing. Shares its helpers with audio.py, which made the film's voices.
"""
import json
import re
import sys
from concurrent.futures import ThreadPoolExecutor

import audio as A

STABILITY = 0.5
SEEDS = [111, 222, 333]
VOICE = "jatayu"
ROOT = A.ROOT


def reading(text, seed, stability=STABILITY):
    settings = {"stability": stability, "similarity_boost": 0.8}
    return A.tts(A.VOICES[VOICE]["id"], text, A.MODEL, settings, seed)


def token_times(al, text, spans):
    """[(start, end)] in seconds for each (from, to) of characters in `text`."""
    chars = al["characters"]
    if "".join(chars) != text:
        # Walk both, letting the model's text differ in spaces.
        where, j = [], 0
        for c in text:
            while j < len(chars) and chars[j] != c and chars[j].isspace():
                j += 1
            where.append(min(j, len(chars) - 1))
            if j < len(chars) and chars[j] == c:
                j += 1
    else:
        where = range(len(text))
    s, e = al["character_start_times_seconds"], al["character_end_times_seconds"]
    out = []
    for a, b in spans:
        idx = [where[i] for i in range(a, b) if text[i].isalnum()] or [where[a]]
        out.append((s[idx[0]], e[idx[-1]]))
    return out


def lay(tokens, offset=0):
    """The text that is read, and where each token is in it."""
    text, spans = "", []
    for t in tokens:
        if text:
            text += " "
        spans.append((offset + len(text), offset + len(text) + len(t["read"])))
        text += t["read"]
    return text, spans


LOOSE = {"jatayu": "J"}


def plain(s):
    """Words as they sound: how the speech model spells a name is not an error."""
    s = re.sub(r"\b(jat[a-z]*u|jatai[a-z]*|jet ?ayu|chatayu|gatayu|ja tayu|jatayou)\b", "jatayu", s.lower())
    # A key's name is written many ways and said one.
    s = re.sub(r"ctrl[ +-]?", "control ", s)
    s = re.sub(r"\b(control|alt|shift)[+-]", r"\1 ", s)
    s = re.sub(r"\bwi-?fi\b", "wifi", s)
    return re.sub(r"\s+", " ", s)


def check(beats_said, wavs):
    heard = A.transcribe(wavs)
    return [(A.word_errors(plain(said), plain(heard.get(str(w), said))), heard.get(str(w), "")) for said, w in zip(beats_said, wavs)]


def quoted(tokens):
    """[(first, last)] of each whole sentence in quotes: what somebody says to
    Jatayu. A word or two in quotes is the narrator's own."""
    out, start = [], None
    for i, t in enumerate(tokens):
        if t["word"].startswith("“"):
            start = i
        if start is not None and "”" in t["word"]:
            if i - start >= 3 and re.search(r"[.?!]”$", t["word"]):
                out.append((start, i))
            start = None
    return out


def quiet(db, lo, hi):
    """The middle of the quietest stretch between two moments, in seconds."""
    i, j = int(lo * 100), max(int(lo * 100) + 1, min(len(db), int(hi * 100)))
    k = i + int(A.np.argmin(db[i:j]))
    l = r = k
    while l > i and db[l - 1] <= db[k] + 6:
        l -= 1
    while r < j - 1 and db[r + 1] <= db[k] + 6:
        r += 1
    return (l + r) / 200


def recast(lid, beat, p, words, voice, work):
    """The beat with its quoted sentences said by somebody else."""
    db, total = A.env_db(A.load(p)), A.duration(p)
    parts, at = [], 0.0  # (wav, words)

    def mine(a, z, ws):
        if not ws:
            return
        s0, s1 = A.speech_bounds(db[int(a * 100):max(int(a * 100) + 1, int(z * 100))])
        a, z = max(a, a + s0 - A.EDGE), min(z, a + s1 + A.EDGE)
        w = work / f"{beat['id']}.part{len(parts)}.wav"
        A.cut(p, w, a, z)
        parts.append((w, A.shift_words(ws, a, z - a)))

    done = 0
    for i, j in quoted(beat["tokens"]):
        a = quiet(db, words[i - 1]["end"] - 0.05, words[i]["start"] + 0.05) if i else 0.0
        z = quiet(db, words[j]["end"] - 0.05, words[j + 1]["start"] + 0.05) if j + 1 < len(words) else total
        mine(at, a, words[done:i])
        toks = [{**t, "read": t["read"].strip("“”")} for t in beat["tokens"][i:j + 1]]
        best = None
        for seed in SEEDS:
            text, spans = lay(toks)
            w, al = A.tts(A.VOICES[voice]["id"], text, A.MODEL, {"stability": STABILITY, "similarity_boost": 0.8}, seed)
            m = work / f"{lid}-{beat['id']}-{voice}{i}-{seed}.wav"
            A.master(w, m)
            s0, s1 = A.speech_bounds(A.env_db(A.load(m)))
            a2, z2 = max(0, s0 - A.EDGE), min(A.duration(m), s1 + A.EDGE)
            c = work / f"{beat['id']}.{voice}{i}.{seed}.wav"
            A.cut(m, c, a2, z2)
            err, heard = check([text], [c])[0]
            ws = [{"word": t["word"], "start": s, "end": e} for t, (s, e) in zip(toks, token_times(al, text, spans))]
            if best is None or err < best[0]:
                best = (err, heard, c, A.shift_words(ws, a2, z2 - a2))
            if not err:
                break
        parts.append((best[2], best[3]))
        done, at = j + 1, z
    mine(at, total, words[done:])
    out, gap = work / f"{beat['id']}.cast.wav", 0.26
    ins = [x for w, _ in parts for x in ("-i", w)]
    chain = "".join(f"[{n}]aresample={A.SR},apad=pad_dur={gap if n + 1 < len(parts) else 0}[p{n}];" for n in range(len(parts)))
    A.run(["ffmpeg", "-v", "error", "-y", *ins, "-filter_complex", chain + "".join(f"[p{n}]" for n in range(len(parts))) + f"concat=n={len(parts)}:v=0:a=1[o]", "-map", "[o]", "-ac", "1", "-c:a", "pcm_f32le", out])
    all_, t = [], 0.0
    for w, ws in parts:
        all_ += [{"word": k["word"], "start": round(k["start"] + t, 3), "end": round(k["end"] + t, 3)} for k in ws]
        t += A.duration(w) + gap
    return out, all_


def one(lid):
    script = json.loads((ROOT / "out/lessons" / f"{lid}.script.json").read_text())
    work = A.WORK / "lessons" / lid
    work.mkdir(parents=True, exist_ok=True)
    out = ROOT / "public/lessons" / lid / "vo"
    out.mkdir(parents=True, exist_ok=True)
    text, laid = "", []
    for b in script["beats"]:
        if text:
            text += "\n\n"
        t, spans = lay(b["tokens"], len(text))
        laid.append(spans)
        text += t
    wav, al = reading(text, SEEDS[0])
    whole = work / f"{lid}-whole.wav"  # its name is the name of the scratch files made from it
    level = A.master(wav, whole)
    db = A.env_db(A.load(whole))
    total = A.duration(whole)
    times = [token_times(al, text, spans) for spans in laid]
    # The quietest moment between one beat's last word and the next one's first.
    cuts = [0.0]
    for a, b in zip(times, times[1:]):
        lo, hi = a[-1][1] - 0.05, b[0][0] + 0.05
        i, j = int(lo * 100), max(int(lo * 100) + 1, int(hi * 100))
        k = i + int(A.np.argmin(db[i:j])) if j <= len(db) else i
        # The middle of the run of quiet around it.
        q = db[k] + 6
        l = r = k
        while l > i and db[l - 1] <= q:
            l -= 1
        while r < j - 1 and db[r + 1] <= q:
            r += 1
        cuts.append((l + r) / 200)
    cuts.append(total)
    beats, wavs, said = {}, [], []
    for n, b in enumerate(script["beats"]):
        a, z = cuts[n], cuts[n + 1]
        seg = db[int(a * 100):max(int(a * 100) + 1, int(z * 100))]
        s0, s1 = A.speech_bounds(seg)
        a2, z2 = max(a, a + s0 - A.EDGE), min(z, a + s1 + A.EDGE)
        p = work / f"{b['id']}.wav"
        A.cut(whole, p, a2, z2)
        wavs.append(p)
        said.append(" ".join(t["read"] for t in b["tokens"]))
        words = [{"word": t["word"], "start": s, "end": e} for t, (s, e) in zip(b["tokens"], times[n])]
        beats[b["id"]] = (p, A.shift_words(words, a2, z2 - a2))
    notes = []
    for (err, heard), b, text_ in zip(check(said, wavs), script["beats"], said):
        if not err:
            continue
        best = (err, None)
        for seed in SEEDS[1:]:
            t, spans = lay(b["tokens"])
            w, al2 = reading(t, seed)
            m = work / f"{lid}-{b['id']}-{seed}.wav"
            A.master(w, m)
            s0, s1 = A.speech_bounds(A.env_db(A.load(m)))
            p = work / f"{b['id']}.{seed}.cut.wav"
            a2, z2 = max(0, s0 - A.EDGE), min(A.duration(m), s1 + A.EDGE)
            A.cut(m, p, a2, z2)
            e2, h2 = check([text_], [p])[0]
            if e2 < best[0]:
                ws = [{"word": k["word"], "start": s, "end": e} for k, (s, e) in zip(b["tokens"], token_times(al2, t, spans))]
                best = (e2, (p, A.shift_words(ws, a2, z2 - a2)))
                heard = h2
            if not e2:
                break
        if best[1]:
            beats[b["id"]] = best[1]
        if best[0]:
            notes.append(f"  ? {lid}/{b['id']}: {best[0]} word(s) differ\n      said:  {text_}\n      heard: {heard}")
    for b in script["beats"]:
        if b.get("quotes"):
            beats[b["id"]] = recast(lid, b, *beats[b["id"]], b["quotes"], work)
    # "Press A": the letter's name, not the article. Nobody can hear that in a
    # transcript, but the article is said in half the time.
    for b in script["beats"]:
        words = beats[b["id"]][1]
        for before, w in zip(words, words[1:]):
            if re.fullmatch(r"A[.,;:?!”]*", w["word"]) and not re.search(r"[.?!:]”?$", before["word"]) and w["end"] - w["start"] < 0.1:
                notes.append(f"  ? {lid}/{b['id']}: the letter A lasts {w['end'] - w['start']:.2f} s, so it may be read as the article")
    index = {}
    for b in script["beats"]:
        p, words = beats[b["id"]]
        final = out / f"{b['id']}.wav"
        A.ffmpeg_af(p, final, "anull", codec="pcm_s16le")
        words, _ = A.refine_words(words, final)
        index[b["id"]] = {"duration": round(A.duration(final), 3), "words": words}
    (ROOT / "lessons/audio").mkdir(parents=True, exist_ok=True)
    (ROOT / "lessons/audio" / f"{lid}.json").write_text(json.dumps({"id": lid, "beats": index}, indent=1, ensure_ascii=False) + "\n")
    spoken = sum(v["duration"] for v in index.values())
    return "\n".join([f"{lid}: {spoken:.1f} s spoken in {len(index)} beats, {level['lufs']} LUFS", *notes])


if __name__ == "__main__":
    A.WORK.mkdir(parents=True, exist_ok=True)
    ids = sys.argv[1:]
    with ThreadPoolExecutor(3) as ex:
        for line in ex.map(one, ids):
            print(line, flush=True)
