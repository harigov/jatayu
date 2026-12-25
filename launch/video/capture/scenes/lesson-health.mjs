// The staging of lesson "health": Friday, December 11, twenty past eight. The
// cover went to the printer yesterday, after four late nights, each with a
// coffee in the afternoon. What is added to Sam's week is what the last
// question needs: those nights, those coffees, a leg day on Thursday evening
// and the arms a week before it.
//
// Nothing medical is on screen: no blood sugar, no condition, and the lab
// report is a running test's.

/** Days with a coffee after two. Yesterday's is not logged yet: the lesson
 *  does that. */
const COFFEES = ['2026-11-17', '2026-11-19', '2026-11-24', '2026-11-26', '2026-12-01', '2026-12-07', '2026-12-08', '2026-12-09']
/** The nights after them, and after yesterday's: [asleep in minutes, score]. */
const YESTERDAY = '2026-12-10'

/** What the running lab printed, by test: [name, unit, low, high, the three
 *  results, oldest first]. */
const TESTS = [
  ['VO2 max', 'mL/kg/min', 38, 52, [41.5, 43.2, 45.1]],
  ['Heart rate at threshold', 'bpm', 150, 178, [163, 165, 168]],
  ['Speed at threshold', 'km/h', 8, 13, [9.1, 9.6, 10.2]],
  ['Running economy', 'mL/kg/km', 180, 230, [222, 217, 212]],
  ['Sweat rate', 'L/h', 0.4, 1.4, [0.9, 0.9, 0.8]],
]
/** [document, title, file, day, which result]. */
const REPORTS = [
  ['doc-run-1', 'Running lab, December 2025', 'running-lab-december-2025.pdf', '2025-12-06'],
  ['doc-run-2', 'Running lab, June', 'running-lab-june.pdf', '2026-06-13'],
]
export const NEW_REPORT = 'Running lab, December.pdf'

// The person in the check-in photos is drawn, with no face, in a T-shirt and
// leggings, in front of the same wall each time. Only the shirt changes.
const SKIN = '#c98f6b', SHADE = '#b57b58', TEE = '#2f7f86', TEE2 = '#276d74', LEG = '#33374f', LEG2 = '#2a2d42', HAIR = '#3b2a24', SHOE = '#f3efe7'
const room = `<rect width="300" height="400" fill="#e9e1d5"/><rect y="0" width="300" height="400" fill="url(#w)"/><rect y="338" width="300" height="62" fill="#c9ae8c"/><rect y="333" width="300" height="6" fill="#f6f1e8"/><defs><linearGradient id="w" x1="0" x2="1" y1="0" y2="0.4"><stop offset="0" stop-color="#fff" stop-opacity=".5"/><stop offset="1" stop-color="#b9a98f" stop-opacity=".25"/></linearGradient></defs>`
const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" width="900" height="1200" viewBox="0 0 300 400">${room}${body}</svg>`
const front = () => svg(`
<ellipse cx="150" cy="366" rx="58" ry="6" fill="#000" opacity=".16"/>
<path d="M120 196C115 236 119 270 124 300C126 318 126 336 126 352L143 352C145 326 147 300 147 278L150 232L153 278C153 300 155 326 157 352L174 352C174 336 174 318 176 300C181 270 185 236 180 196Z" fill="${LEG}"/>
<path d="M150 232L153 278C153 300 155 326 157 352L174 352C174 336 174 318 176 300C181 270 185 236 180 196L168 196C170 230 160 236 150 232Z" fill="${LEG2}" opacity=".7"/>
<path d="M122 350C120 358 112 361 111 365L142 365C144 360 143 354 143 350ZM178 350C180 358 188 361 189 365L158 365C156 360 157 354 157 350Z" fill="${SHOE}"/>
<path d="M104 136C98 160 96 184 92 206C90 216 88 222 91 228C94 232 98 228 99 220C105 198 112 172 114 146ZM196 136C202 160 204 184 208 206C210 216 212 222 209 228C206 232 202 228 201 220C195 198 188 172 186 146Z" fill="${SKIN}"/>
<path d="M134 96C120 99 109 104 105 114C101 124 100 138 98 152L115 156L119 134C120 158 119 180 118 204C138 209 162 209 182 204C181 180 180 158 181 134L185 156L202 152C200 138 199 124 195 114C191 104 180 99 166 96C160 104 140 104 134 96Z" fill="${TEE}"/>
<path d="M166 96C180 99 191 104 195 114C199 124 200 138 202 152L185 156L181 134C180 158 181 180 182 204C176 205.500 170 206.500 164 207C172 170 172 130 160 101Z" fill="${TEE2}" opacity=".75"/>
<path d="M140 78L140 97C145 103 155 103 160 97L160 78Z" fill="${SHADE}"/>
<path d="M130 60C130 80 139 90 150 90C161 90 170 80 170 60C170 44 162 36 150 36C138 36 130 44 130 60Z" fill="${SKIN}"/>
<path d="M127 64C123 40 134 26 151 26C168 26 177 40 173 64C171 58 169 54 166 50C156 54 142 52 135 48C131 53 129 58 127 64Z" fill="${HAIR}"/>`)
const side = () => svg(`
<ellipse cx="152" cy="366" rx="46" ry="6" fill="#000" opacity=".16"/>
<path d="M131 196C126 222 132 250 136 280C138 304 138 330 138 352L156 352C160 326 166 300 166 276C168 246 172 220 168 196Z" fill="${LEG}"/>
<path d="M131 196C126 222 132 250 136 280C138 304 138 330 138 352L146 352C147 320 146 290 143 262C141 240 141 216 144 196Z" fill="${LEG2}" opacity=".8"/>
<path d="M137 349C135 356 135 361 136 365L176 365C176 359 166 357 157 349Z" fill="${SHOE}"/>
<path d="M140 78L138 100L160 100L159 80Z" fill="${SHADE}"/>
<path d="M136 97C127 106 124 124 126 146C128 168 131 186 130 204C142 208 158 208 169 204C171 184 175 162 174 140C173 118 168 102 158 97C152 101 142 101 136 97Z" fill="${TEE}"/>
<path d="M136 97C127 106 124 124 126 146C128 168 131 186 130 204L140 206C141 176 137 150 137 128C137 114 139 104 143 99.500Z" fill="${TEE2}" opacity=".8"/>
<path d="M141 146C141 172 144 192 150 212C152 222 153 228 157 229C161 228 160 220 159 210C157 190 158 170 158 146Z" fill="${SKIN}"/>
<path d="M137 118C136 132 137 144 139 156L161 156C162 142 162 130 160 118C156 107 141 107 137 118Z" fill="${TEE2}"/>
<path d="M133 58C132 78 141 90 153 90C162 90 168 85 168 78C168 74 172 72 172 69C172 66 168 64 168 58C168 44 162 36 150 36C139 36 133 44 133 58Z" fill="${SKIN}"/>
<path d="M165 48C160 52 154 54 149 54C150 62 147 68 143 72C141 80 137 82 134 78C126 66 124 26 152 26C164 26 170 36 165 48Z" fill="${HAIR}"/>`)
const SHIRTS = { now: [TEE, TEE2], 28: ['#b5653f', '#98522f'], 56: ['#8a8f98', '#737883'], 84: ['#c49a3f', '#a68031'] }
const shirt = (svg, [a, b]) => svg.replaceAll(TEE, a).replaceAll(TEE2, b)

// Lunch, from above: fish, potatoes, a green salad.
const potato = (x, y, r) => `<g transform="translate(${x} ${y}) rotate(${r})"><ellipse rx="27" ry="21" fill="#d9b45f"/><ellipse cx="-3" cy="-4" rx="22" ry="15" fill="#ecce82"/><path d="M-8 -11l3 6M2 -12l2 5M10 -8l3 4" stroke="#6d8a3b" stroke-width="2.4" stroke-linecap="round"/></g>`
const leaf = (x, y, r, k, c) => `<g transform="translate(${x} ${y}) rotate(${r}) scale(${k})"><path d="M0 -34C20 -30 27 -10 22 8C18 26 6 34 0 36C-8 33 -20 24 -23 7C-27 -12 -18 -30 0 -34Z" fill="${c}"/><path d="M0 -26V30M0 -8L12 -18M0 6L14 -4M0 -4L-13 -14M0 12L-14 2" stroke="#dfe9b8" stroke-width="2" opacity=".6" fill="none"/></g>`
const LUNCH = `<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="900" viewBox="0 0 480 360"><rect width="480" height="360" fill="#a9764d"/><g stroke="#8f6140" stroke-width="2" opacity=".6"><path d="M0 74H480M0 158H480M0 246H480M0 322H480"/></g><ellipse cx="246" cy="190" rx="166" ry="162" fill="#000" opacity=".2"/><circle cx="240" cy="180" r="160" fill="#f6f3ec"/><circle cx="240" cy="180" r="126" fill="#fdfbf6"/><circle cx="240" cy="180" r="126" fill="none" stroke="#e4ded2" stroke-width="2"/>
<g transform="translate(214 150) rotate(-14)"><path d="M-92 4C-70 -30 -10 -40 40 -26C58 -20 68 -10 76 -2L104 -22C100 -6 100 8 106 24L76 8C62 22 34 34 -4 33C-46 32 -78 22 -92 4Z" fill="#b98d57"/><path d="M-84 3C-62 -24 -8 -32 38 -20C52 -15 62 -8 70 0C40 -6 -20 -8 -84 3Z" fill="#dcb67d"/><path d="M-50 -14l8 34M-24 -20l9 44M4 -22l9 46M32 -18l7 36" stroke="#7d5731" stroke-width="4" stroke-linecap="round" opacity=".7"/><circle cx="-70" cy="-1" r="3.600" fill="#3a2a1c"/></g>
${potato(186, 236, 12)}${potato(238, 252, -18)}${potato(222, 212, 30)}${leaf(314, 200, 20, 1, '#4f8a3a')}${leaf(292, 238, -40, 1.05, '#6ba548')}${leaf(338, 232, 70, 0.95, '#3f7a34')}${leaf(316, 252, 120, 0.8, '#7fb557')}<circle cx="300" cy="216" r="11" fill="#cf4632"/><circle cx="330" cy="212" r="10" fill="#d9583f"/><circle cx="312" cy="238" r="10" fill="#c43d2b"/>
<g transform="translate(286 120) rotate(24)"><path d="M-24 0A24 24 0 0 1 24 0Z" fill="#f2cf3a"/><path d="M-19 -1A19 19 0 0 1 19 -1Z" fill="#fae98f"/><path d="M0 -1V-18M-1 -1L-12 -13M1 -1L12 -13" stroke="#f2cf3a" stroke-width="2"/></g></svg>`

/** What is added in the lesson, for `setInputFiles`. */
// As large as a photo is, since the app says how large.
const file = (name, svg) => ({ name, mimeType: 'image/svg+xml', buffer: Buffer.from(svg.replace('</svg>', `<!--${'.'.repeat(380_000)}--></svg>`)) })
export const PHOTOS = { front: file('body-front-now.jpg', front()), side: file('body-side-now.jpg', side()), lunch: file('lunch.jpg', LUNCH) }

/** The demo draws every picture as a landscape and every PDF as a sample
 *  page. These are the lesson's own. */
function pictures(D) {
  const url = (svg) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
  const page = (date, column) => {
    const text = (t, size, x, y, bold) => `BT /F${bold ? 2 : 1} ${size} Tf ${x} ${y} Td (${t}) Tj ET`
    const rule = (y, w, x0 = 56, x1 = 556) => `${w} w ${x0} ${y} m ${x1} ${y} l S`
    const lines = [
      '0.18 0.42 0.45 rg 56 716 34 34 re f', '1 1 1 rg', text('EC', 17, 61, 727, true),
      '0.13 0.13 0.15 rg', text('Est\xfadio Corre', 20, 102, 734, true), text('Running lab, Lisbon', 11, 102, 717),
      '0.75 G', rule(698, 1), text('Running test', 24, 56, 658, true), text(`Sam Weatherby, ${date}`, 13, 56, 636),
      text('Test', 11, 56, 596, true), text('Result', 11, 268, 596, true), text('Usual range', 11, 428, 596, true), '0.3 G', rule(586, 1.2),
    ]
    D.TESTS.forEach(([name, unit, low, high, values], i) => {
      const y = 556 - i * 40
      lines.push(text(name, 14, 56, y), text(`${values[column]} ${unit}`, 14, 268, y, true), text(`${low} to ${high}`, 14, 428, y), '0.85 G', rule(y - 15, 0.8))
    })
    lines.push(text('Treadmill, six steps of four minutes, one percent grade.', 11, 56, 336), text('Easy runs: stay under 145 beats a minute. Next test in six months.', 11, 56, 318))
    const content = lines.join('\n')
    const font = (name) => `<< /Type /Font /Subtype /Type1 /BaseFont /${name} /Encoding /WinAnsiEncoding >>`
    const objects = ['<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> >>', `<< /Length ${content.length} >>\nstream\n${content}\nendstream`, font('Helvetica'), font('Helvetica-Bold')]
    let out = '%PDF-1.4\n'
    const offsets = objects.map((body, i) => {
      const at = out.length
      out += `${i + 1} 0 obj\n${body}\nendobj\n`
      return at
    })
    const xref = out.length
    out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${offsets.map((o) => `${String(o).padStart(10, '0')} 00000 n \n`).join('')}`
    out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`
    return `data:application/pdf;base64,${btoa(out)}`
  }
  const was = mockFileUrl
  mockFileUrl = (id) => {
    const name = db().files.find((f) => f.id === id)?.name ?? ''
    if (D.PICTURES[name]) return url(D.PICTURES[name])
    if (name === 'running-lab-december-2025.pdf') return page('December 6, 2025', 0)
    if (name === 'running-lab-june.pdf') return page('June 13, 2026', 1)
    if (name === D.NEW_REPORT) return page('December 5, 2026', 2)
    return was(id)
  }
}

function health(D) {
  const LATE = new Set([...D.COFFEES, D.YESTERDAY])

  // A late, broken night after each afternoon with a coffee, and an ordinary
  // seven hours after the others.
  makeNight = (date) => {
    const r = prng(hash(`lesson-night:${date}`))
    const late = LATE.has(addDays(date, -1))
    const thisWeek = date > '2026-12-07'
    const bed = at(addDays(date, -1), late ? 24 : 23, (late ? (thisWeek ? 32 : 5) : 8) + Math.floor(r() * (late ? 16 : 26)))
    const wake = at(date, 7, 2 + Math.floor(r() * 16))
    const segs = []
    let t = bed
    const push = (stage, minutes) => {
      const end = Math.min(t + Math.round(minutes) * MIN, wake)
      if (end > t) segs.push({ stage, start: t, end })
      t = Math.max(t, end)
    }
    push('awake', late ? 24 + r() * 10 : 12 + r() * 8)
    for (let cycle = 0; t < wake - 14 * MIN; cycle++) {
      push('core', 24 + r() * 14)
      push('deep', (cycle === 0 ? 30 : cycle === 1 ? 20 : 5) * (late ? 0.62 : 1) + r() * 6)
      push('core', 16 + r() * 12)
      push('rem', (cycle < 2 ? 12 : 22) * (late ? 0.7 : 1) + r() * 6)
      push('awake', late ? (date === TODAY ? 14 : 9) + r() * 5 : r() < 0.6 ? 3 + r() * 4 : 0)
    }
    if (t < wake) push('core', (wake - t) / MIN)
    return { date, bed, wake, segs, hrv: date === TODAY ? 42 : Math.round((late ? 40 : 47) + (r() - 0.5) * 9), resp: round(14.2 + r() * 1.6, 1) }
  }

  // Breakfast is not logged yet this morning, and the only coffees after two
  // are the ones above.
  const meals0 = buildMeals
  buildMeals = () => {
    meals0()
    meals = meals.filter((m) => dayOf(Date.parse(m.at)) !== TODAY && m.slot !== 'snack')
    for (const day of D.COFFEES) {
      const made = makeMeal(day, 'snack', 16 * 60 + (hash(day) % 40), { name: 'Coffee with milk', parts: [['f-coffee', 1, '1 cup']] })
      if (made) meals.push(made)
    }
    meals.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
  }

  const workouts0 = buildWorkouts
  buildWorkouts = () => {
    workouts0()
    workouts = workouts.filter((w) => w.activity !== 'strength_training')
    // Three lines of [exercise, name, sets, reps, kilograms, effort].
    const strength = (day, h, m, minutes, name, lines) => {
      const start = at(day, h, m)
      const end = start + minutes * MIN
      if (end > NOW) return
      let done = start
      const exercises = lines.map(([exercise, title, sets, reps, kg, rpe]) => ({
        exercise, name: title, note: '',
        sets: Array.from({ length: sets }, () => ({ reps, weightKg: kg, seconds: null, metres: null, rpe, kind: 'working', doneAt: iso((done += 3 * MIN)) })),
      }))
      const stamp = iso(end)
      workouts.push({
        id: nextId('wk'), activity: 'strength_training', name, start: iso(start), end: stamp, offsetMin: 0, indoor: true,
        source: TYPED, sourceId: null, externalId: '', note: '', key: '', hidden: false, createdAt: stamp, updatedAt: stamp,
        activeEnergyKcal: minutes * 5, totalEnergyKcal: minutes * 7, avgHr: 112, maxHr: 138, effort: 6, exercises,
      })
    }
    for (let week = 0; week < 6; week++) {
      const kg = 24 - week * 2
      strength(addDays('2026-12-10', -7 * week), 17, 30, 45, 'Leg day', [
        ['Goblet_Squat', 'Goblet Squat', 4, 10, kg, 8],
        ['Leg_Press', 'Leg Press', 4, 12, 60 - week * 5, 8],
        ['Leg_Extensions', 'Leg Extensions', 3, 12, 25 - week, 8],
        ['Romanian_Deadlift', 'Romanian Deadlift', 3, 10, kg + 6, 8],
        ['Standing_Calf_Raises', 'Standing Calf Raises', 4, 15, 30, 8],
      ])
      if (week > 0) strength(addDays('2026-12-11', -7 * week), 8, 5, 30, 'Arms and back', [
        ['One-Arm_Dumbbell_Row', 'One-Arm Dumbbell Row', 3, 10, week > 2 ? 10 : 12, 7],
        ['Pushups', 'Pushups', 3, week > 2 ? 8 : 10, null, 7],
        ['Side_Lateral_Raise', 'Side Lateral Raise', 3, 12, 5, 7],
      ])
    }
    workouts.sort((a, b) => Date.parse(a.start) - Date.parse(b.start))
  }

  // What is taken is not this lesson's, and nobody else's to read.
  const doses0 = buildDoses
  buildDoses = () => {
    doses0()
    doses = []
    medications = []
  }

  // The body's own colors say how the legs are after Thursday, not a pain.
  const mind0 = buildMind
  buildMind = () => {
    mind0()
    for (let i = mindEntries.length - 1; i >= 0; i--) if (!['mood'].includes(mindEntries[i].kind.type)) mindEntries.splice(i, 1)
  }

  // Three check-ins before today's, four weeks apart: what running, and arms
  // once a week, have done.
  buildBodyCheckins = () => {
    bodyCheckins.length = 0
    for (const [ago, fat, legs, arms, waist, summary] of D.CHECKINS) {
      const t = at(addDays(TODAY, -ago), 8, 30)
      const stamp = iso(t)
      const id = nextId('bodyCheckin')
      const photo = mockHealthFile(`body-front-${ago}.jpg`, 1_420_000, stamp)
      const sizes = { chest: arms / 2, back: arms, shoulders: arms, arms, forearms: arms / 2, waist, glutes: legs, thighs: legs, calves: legs }
      bodyCheckins.push({ id, at: stamp, offsetMin: 0, source: 'photos', photos: [{ file: photo.id, view: 'front' }], bodyFatPct: fat, sizes, summary, note: '', createdAt: stamp, updatedAt: stamp })
      mockFileUsed(photo.id, { owner: { kind: 'bodyCheckin', id }, title: summary, when: stamp })
    }
  }

  const care0 = buildCare
  buildCare = () => {
    care0()
    conditions = []
    labs = []
    documents = []
    D.REPORTS.forEach(([id, title, fileName, date], i) => {
      const when = iso(at(date, 12))
      const f = mockHealthFile(fileName, 182_000, when)
      documents.push({
        id, title, kind: 'labReport', date, provider: 'Estúdio Corre',
        files: [{ file: f.id, name: f.name, mime: f.mime, size: f.size }],
        text: '', fhir: [], extraction: 'done', extractionError: '', pendingLabs: [], conditionIds: [], externalId: '', notes: '', createdAt: when, updatedAt: when,
      })
      for (const [name, unit, low, high, values] of D.TESTS)
        labs.push(lab(nextId('lab-run'), '', name, values[i], unit, low, high, daysApart(date, TODAY), { documentId: id, origin: 'extracted', lab: 'Estúdio Corre', panel: 'Running test' }))
    })
    for (const d of documents) usePages(d)
  }
  // What is read off the page, as the model proposes it.
  extract = (id) => {
    const doc = documents.find((d) => d.id === id)
    Object.assign(doc, { extraction: 'proposed', extractionError: '', updatedAt: new Date().toISOString() })
    doc.pendingLabs = D.TESTS.map(([name, unit, low, high, values]) =>
      lab(nextId('lab-new'), '', name, values[2], unit, low, high, 6, { documentId: id, origin: 'extracted', lab: 'Estúdio Corre', panel: 'Running test', refText: `${low} to ${high}` }))
    return doc
  }

  // Today against the last thirty days, by the service's own sum: 0.35 of
  // heart rate variability, 0.2 of resting heart rate, 0.3 of sleep.
  readiness = (date) => {
    const night = nights.find((n) => n.date === date)
    const sleep = night ? Math.round(nightRecord(night).score) : null
    if (sleep === null) return { date, score: null, parts: [] }
    const before = nights.filter((n) => n.date < date).slice(-30)
    const mean = (f) => before.reduce((n, x) => n + f(x), 0) / before.length
    const sd = (f) => Math.sqrt(mean((x) => (f(x) - mean(f)) ** 2))
    const clampScore = (v) => Math.round(Math.max(0, Math.min(100, v)))
    const usual = mean((n) => n.hrv)
    const hrv = clampScore(50 + (15 * (night.hrv - usual)) / Math.max(5, sd((n) => n.hrv)))
    const rate = date === TODAY ? 59 : 58
    const resting = clampScore(50 - (15 * (rate - 58.4)) / 2.2)
    return {
      date,
      score: Math.round((0.35 * hrv + 0.2 * resting + 0.3 * sleep) / 0.85),
      parts: [
        { key: 'hrv', label: 'HRV', value: night.hrv, baseline: round(usual, 1), unit: 'ms', score: hrv },
        { key: 'resting_hr', label: 'Resting heart rate', value: rate, baseline: 58.4, unit: 'bpm', score: resting },
        { key: 'sleep', label: 'Sleep', value: sleep, baseline: round(mean((n) => nightRecord(n).score), 1), unit: 'score', score: sleep },
      ],
    }
  }

  const sources1 = buildSources
  buildSources = () => {
    sources1()
    settings.priority = [PHONE, WATCH]
    settings.routines = [{
      id: 'routine-arms', name: 'Arms and back',
      items: [
        { exercise: 'One-Arm_Dumbbell_Row', name: 'One-Arm Dumbbell Row', sets: 3, reps: 10, weightKg: 12 },
        { exercise: 'Pushups', name: 'Pushups', sets: 3, reps: 10 },
        { exercise: 'Side_Lateral_Raise', name: 'Side Lateral Raise', sets: 3, reps: 12, weightKg: 5 },
      ],
    }]
  }
  // What the watch counted between the workout and lunch.
  const afternoon = () => {
    const eight = at(TODAY, 8, 20)
    for (const [m, minutes, steps] of [[0, 40, 460], [40, 60, 1240], [100, 60, 610], [160, 60, 730], [220, 60, 1980], [280, 10, 140]]) {
      put('steps', eight + m * MIN, minutes * MIN, steps, WATCH)
      put('walking_running_distance', eight + m * MIN, minutes * MIN, round(steps * 0.74), WATCH)
      put('active_energy', eight + m * MIN, minutes * MIN, round(steps * 0.045 + (m ? 0 : 118)), WATCH)
    }
    put('exercise_time', eight, 22 * MIN, 22, WATCH)
    put('exercise_time', eight + 235 * MIN, 14 * MIN, 14, WATCH)
    for (let h = 8; h <= 12; h++) put('stand_hour', at(TODAY, h), HOUR, 1, WATCH)
  }
  window.__hl = { afternoon, nights: () => nights.map(nightRecord), readiness, workouts: () => workouts, meals: () => meals, insights: () => healthDashboard(TODAY, 90).insights }
}

/** [days ago, body fat, legs, arms, waist, what Jatayu said]. */
const CHECKINS = [
  [84, 25, -0.1, -0.2, 0.1, 'The first check-in, to compare the next ones against.'],
  [56, 24.5, 0, -0.12, 0.06, 'Legs look a little firmer. The rest is steady.'],
  [28, 23.5, 0.1, -0.02, 0.02, 'Calves and thighs are a touch stronger. The rest is steady.'],
]
const PICTURES = {
  'body-front-now.jpg': front(),
  'body-side-now.jpg': side(),
  'lunch.jpg': LUNCH,
  ...Object.fromEntries([28, 56, 84].map((ago) => [`body-front-${ago}.jpg`, shirt(front(), SHIRTS[ago])])),
}

const json = JSON.stringify
export const staging = {
  now: '2026-12-11T08:20:00Z',
  wait: 5000,
  append: {
    'mock-health.ts': `\n;(${health})(${json({ COFFEES, YESTERDAY, TESTS, REPORTS, CHECKINS })});\n`,
    'mock-files.ts': `\n;(${pictures})(${json({ TESTS, PICTURES, NEW_REPORT })});\n`,
  },
  answers: {
    // The bird over the chat is drawn in 3D, which is slow to photograph.
    agent_settings: 'async (a, was) => ({ ...(await was()), companion: null })',
    // What the model sees in the lesson's own photos.
    estimate_body_checkin: `async (a, was) => ({ ...(await was()), bodyFatPct: 23.5, sizes: { chest: 0.05, back: 0.1, shoulders: 0.12, arms: 0.12, forearms: 0.05, waist: 0, glutes: 0.16, thighs: 0.2, calves: 0.2 }, summary: 'Legs and shoulders look a little stronger than in November. The waist is about the same.' })`,
    estimate_meal_photo: `async () => {
      const item = (name, grams, kcal, protein, carbs, fat, doubt) => ({ foodId: null, name, amount: grams, unit: 'g', grams, estimated: true, ...(doubt ? { doubt } : {}), nutrients: { kcal, proteinG: protein, carbsG: carbs, fatG: fat, extra: {} } })
      return [item('Grilled fish', 160, 256, 35, 0, 12), item('Boiled potatoes', 180, 156, 3, 36, 0, '150 to 220 g; some are under the fish'), item('Green salad with tomato', 90, 25, 2, 4, 0)]
    }`,
  },
}
