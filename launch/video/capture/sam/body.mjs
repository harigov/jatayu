// Sam's body, screen, money and practice, for the lessons. What is true of Sam
// is in README.md.
//
// Data first, then one glue function for each of the demo's modules. A glue
// function is never run here: its source is added to the end of the module it
// is named for, so the module's own arrays and functions are in reach.
// Amounts of money are in cents.

// ── Health ────────────────────────────────────────────────────────────────

// [id, name, kcal, protein, carbs, fat, fiber (per 100 g), serving, grams, micros]
const FOODS = [
  ['f-porridge', 'Porridge with milk', 95, 4, 13, 3, 1.6, '1 bowl', 280, { calcium_mg: 80, magnesium_mg: 26, iron_mg: 0.9 }],
  ['f-pear', 'Pear', 57, 0.4, 15, 0.1, 3.1, '1 pear', 160, { vitamin_c_mg: 4, potassium_mg: 116 }],
  ['f-orange', 'Orange', 47, 0.9, 12, 0.1, 2.4, '1 orange', 150, { vitamin_c_mg: 53, potassium_mg: 181 }],
  ['f-bread', 'Sourdough bread', 250, 9, 48, 1.5, 3, '1 slice', 50, { iron_mg: 2.4, magnesium_mg: 30 }],
  ['f-cheese', 'Fresh cheese', 160, 11, 4, 11, 0, '1 piece', 60, { calcium_mg: 250 }],
  ['f-tomato', 'Tomato', 18, 0.9, 3.9, 0.2, 1.2, '1 tomato', 120, { vitamin_c_mg: 14, potassium_mg: 237 }],
  ['f-egg', 'Egg', 143, 12.6, 0.7, 9.5, 0, '1 egg', 55, { vitamin_d_ug: 2, iron_mg: 1.8 }],
  ['f-yogurt', 'Plain yogurt', 65, 4, 5, 3.3, 0, '1 pot', 125, { calcium_mg: 140 }],
  ['f-caldo', 'Caldo verde', 55, 2, 6, 2.5, 1, '1 bowl', 350, { vitamin_c_mg: 9, potassium_mg: 190, iron_mg: 0.6 }],
  ['f-sardine', 'Grilled sardines', 208, 24, 0, 12, 0, '3 sardines', 130, { vitamin_d_ug: 6, calcium_mg: 240, iron_mg: 2.4 }],
  ['f-potato', 'Boiled potatoes', 86, 1.9, 20, 0.1, 1.8, '1 portion', 180, { potassium_mg: 379, vitamin_c_mg: 8 }],
  ['f-salad', 'Green salad with olive oil', 80, 1.2, 3, 7, 1.5, '1 plate', 120, { vitamin_c_mg: 12, potassium_mg: 200 }],
  ['f-stew', 'Chickpea and spinach stew', 120, 6, 15, 4, 4.5, '1 bowl', 320, { iron_mg: 2.2, magnesium_mg: 44, potassium_mg: 300 }],
  ['f-rice', 'Tomato rice', 125, 2.5, 24, 2, 0.8, '1 portion', 220, { potassium_mg: 110 }],
  ['f-lentil', 'Lentil soup', 80, 5, 12, 1.5, 3.5, '1 bowl', 350, { iron_mg: 1.6, magnesium_mg: 24, potassium_mg: 240 }],
  ['f-pasta', 'Pasta with zucchini', 140, 5, 22, 4, 1.8, '1 plate', 320, { magnesium_mg: 25, iron_mg: 0.9 }],
  ['f-fish', 'Grilled sea bass', 124, 23, 0, 3, 0, '1 fillet', 150, { vitamin_d_ug: 5, magnesium_mg: 41, potassium_mg: 330 }],
  ['f-greens', 'Sautéed greens', 70, 3, 5, 4.5, 3, '1 portion', 140, { vitamin_c_mg: 30, calcium_mg: 110, iron_mg: 1.2 }],
  ['f-nata', 'Pastel de nata', 298, 5, 37, 14, 1, '1 pastry', 60, {}],
  ['f-coffee', 'Coffee with milk', 40, 2, 3, 2, 0, '1 cup', 150, { calcium_mg: 70, caffeine_mg: 40 }],
  ['f-walnut', 'Walnuts', 654, 15, 14, 65, 6.7, '1 handful', 25, { magnesium_mg: 158 }],
]

// [name, [food, servings]...] for each meal of the day.
const MEALS = {
  breakfast: [
    ['Porridge with pear', ['f-porridge', 1], ['f-pear', 1], ['f-walnut', 1]],
    ['Toast with fresh cheese and tomato', ['f-bread', 2], ['f-cheese', 1], ['f-tomato', 1], ['f-coffee', 1]],
    ['Eggs on sourdough', ['f-egg', 2], ['f-bread', 2], ['f-orange', 1]],
    ['Yogurt, pear and walnuts', ['f-yogurt', 2], ['f-pear', 1], ['f-walnut', 1]],
  ],
  lunch: [
    ['Caldo verde and bread', ['f-caldo', 1], ['f-bread', 2], ['f-cheese', 1], ['f-orange', 1]],
    ['Chickpea and spinach stew', ['f-stew', 1], ['f-bread', 1], ['f-yogurt', 1]],
    ['Lentil soup and toast', ['f-lentil', 1], ['f-bread', 2], ['f-egg', 1]],
    ['Tomato rice with egg', ['f-rice', 1], ['f-egg', 2], ['f-salad', 1]],
  ],
  dinner: [
    ['Sardines, potatoes and salad', ['f-sardine', 1], ['f-potato', 1], ['f-salad', 1], ['f-bread', 1]],
    ['Sea bass with greens', ['f-fish', 1], ['f-potato', 1], ['f-greens', 1]],
    ['Pasta with zucchini', ['f-pasta', 1], ['f-salad', 1]],
    ['Chickpea stew and rice', ['f-stew', 1], ['f-rice', 1], ['f-greens', 1]],
    ['Soup, bread and cheese', ['f-caldo', 1], ['f-bread', 2], ['f-cheese', 1]],
  ],
  snack: [
    ['Pastel de nata and coffee', ['f-nata', 1], ['f-coffee', 1]],
    ['A pear', ['f-pear', 1]],
    ['Walnuts', ['f-walnut', 1]],
    ['An orange', ['f-orange', 1]],
  ],
}

// The blood test of November 12, and the yearly one before it:
// [code, name, value, unit, low, high, panel, value a year before].
const BLOOD = [
  ['1989-3', '25-hydroxy vitamin D', 18, 'ng/mL', 30, 100, 'Vitamins', 31],
  ['718-7', 'Hemoglobin', 13.9, 'g/dL', 12, 17.5, 'Blood count', 14.1],
  ['2276-4', 'Ferritin', 58, 'ng/mL', 15, 300, 'Blood count', 64],
  ['2132-9', 'Vitamin B12', 430, 'pg/mL', 200, 900, 'Vitamins', 455],
  ['3016-3', 'TSH', 1.8, 'mIU/L', 0.4, 4, 'Thyroid', 1.6],
  ['1558-6', 'Glucose, fasting', 87, 'mg/dL', 70, 99, 'Metabolic', 89],
  ['2093-3', 'Total cholesterol', 174, 'mg/dL', null, 200, 'Lipid panel', 181],
  ['13457-7', 'LDL cholesterol', 92, 'mg/dL', null, 116, 'Lipid panel', 99],
  ['2085-9', 'HDL cholesterol', 63, 'mg/dL', 40, null, 'Lipid panel', 58],
  ['2571-8', 'Triglycerides', 88, 'mg/dL', null, 150, 'Lipid panel', 97],
  ['2160-0', 'Creatinine', 0.9, 'mg/dL', 0.6, 1.3, 'Kidneys', 0.9],
]

// [days before December 7, how pleasant -3..3, feelings, what about, note]
const MOODS = [
  [1, 2, ['calm', 'content'], ['friends'], 'Slow Sunday.'],
  [2, 2, ['proud'], ['fitness'], 'Eight kilometers without stopping.'],
  [3, 1, ['hopeful'], ['work'], ''],
  [5, -1, ['tired'], ['work'], 'Up too late on the harbor spread.'],
  [7, 2, ['happy', 'grateful'], ['friends'], ''],
  [9, 0, ['indifferent'], ['tasks'], ''],
  [11, 3, ['joyful'], ['hobbies'], 'Sourdough came out right.'],
  [13, -1, ['stressed'], ['money'], 'Invoices and the tax estimate.'],
  [15, 1, ['calm'], ['health'], ''],
  [18, 2, ['content'], ['family'], 'Long call with Dad.'],
  [21, 1, ['relaxed'], ['weather'], ''],
  [24, -1, ['drained'], ['work'], ''],
  [27, 2, ['satisfied'], ['work'], 'Chapter four is sketched.'],
]

// ── Screen time ───────────────────────────────────────────────────────────

const SCREEN_CATEGORIES = [
  ['drawing', 'Drawing', '#4338ca'],
  ['admin', 'Studio admin', '#0f766e'],
  ['chat', 'Chat', '#a21caf'],
  ['reading', 'Reading', '#b45309'],
]
// app: [name, category, minutes low, high, weight by day, weight early and late, window titles]
const SCREEN_APPS = [
  ['canvas', 'Canvas', 'drawing', 14, 38, 10, 1, ['The Lantern Keeper, cover', 'The Lantern Keeper, spread 15', 'The Lantern Keeper, chapter four', 'Market stall, price cards', 'Print shop, harbor at six']],
  ['browser', 'Browser', 'reading', 3, 12, 2, 4, []],
  ['mail', 'Mail', 'admin', 2, 9, 2, 3, ['Inbox']],
  ['chat', 'Chat', 'chat', 1, 6, 1, 3, ['Studio building', 'Ana']],
  ['jatayu', 'Jatayu', 'admin', 2, 7, 2, 2, ['Home', 'Tasks', 'Calendar']],
]
// [host, title]
const SITES = [
  ['harbourreview.example', 'The week in five stories'],
  ['morningsketch.example', 'One drawing a day: hands'],
  ['paperandpine.example', 'Cold pressed paper, 300 gsm'],
  ['papelariacentral.example', 'Brushes'],
  ['folio.example', 'Your portfolio'],
  ['lisbontransit.example', 'Line 28 timetable'],
]

// ── Money ─────────────────────────────────────────────────────────────────

const BANK = 'Banco Miradouro'
// [id, name, official name, last four, kind, subtype, balance]
const ACCOUNTS = [
  ['acct-checking', 'Current account', 'Miradouro Current', '3207', 'cash', 'checking', 324_018],
  ['acct-savings', 'Tax savings', 'Miradouro Savings', '8854', 'cash', 'savings', 286_000],
  ['acct-card', 'Miradouro card', 'Miradouro Credit', '6120', 'credit', 'credit card', 21_460],
  ['acct-cash', 'Cash', '', '', 'cash', '', 4_500],
]
// Every month: [day, account, payee, amount, category]
const MONTHLY = [
  [1, 'acct-checking', 'Graça flat rent', -95_000, 'Rent & mortgage'],
  [1, 'acct-checking', 'Studio share, Rua da Fonte', -22_000, 'Studio rent'],
  [2, 'acct-checking', 'Lisbon Transit', -4_000, 'Public transit'],
  [3, 'acct-checking', 'Transfer to tax savings', -35_000, 'Transfer'],
  [3, 'acct-savings', 'Transfer from current', 35_000, 'Transfer'],
  [8, 'acct-card', 'Lumen TV', -899, 'Subscriptions'],
  [10, 'acct-checking', 'Águas e Luz da Graça', -6_430, 'Utilities'],
  [12, 'acct-card', 'Tejo Mobile', -1_800, 'Utilities'],
  [16, 'acct-card', 'Folio Pro', -600, 'Subscriptions'],
  [17, 'acct-card', 'Tidepool', -999, 'Subscriptions'],
  [5, 'acct-card', 'Ledgerly Solo', -1_200, 'Subscriptions'],
]
// Now and then: [every n days, first days ago, account, category, [payee, amount]...]
const SPENDING = [
  [4, 2, 'acct-card', 'Groceries', ['Mercado da Graça', -2_385], ['Mercearia Sol', -1_240], ['Mercado da Graça', -3_610], ['Padaria Clara', -640]],
  [6, 1, 'acct-card', 'Restaurants', ['Café da Graça', -1_450], ['Tasca do Largo', -2_200], ['Café da Graça', -980]],
  [3, 0, 'acct-cash', 'Coffee', ['Café da Graça', -220], ['Quiosque do Miradouro', -180]],
  [19, 6, 'acct-card', 'Art supplies', ['Papelaria Central', -3_840], ['Oficina Mendes', -5_200], ['Papelaria Central', -1_675]],
  [41, 17, 'acct-card', 'General merchandise', ['Loja do Bairro', -2_890], ['Casa do Livro', -1_850]],
  [53, 23, 'acct-checking', 'Pharmacy', ['Farmácia da Graça', -1_480]],
]
// Money that came in: [days ago, payee, amount, category, note]
const INCOME = [
  // The contract's first third: the next comes when the cover is delivered.
  [6, 'Tidewick Press', 100_000, 'Client work', 'Invoice 0140, first payment'],
  [5, 'Ledger & Lark', 48_000, 'Client work', 'Calendar prints'],
  [3, 'Print shop payout', 21_200, 'Print sales', ''],
  [19, 'Print shop payout', 17_450, 'Print sales', ''],
  [33, 'Osei Maps', 64_000, 'Client work', 'Invoice 0137, two maps'],
  [36, 'Tile museum shop', 150_000, 'Client work', 'Invoice 0138, postcards'],
  [47, 'Print shop payout', 19_800, 'Print sales', ''],
]
// Once: [days ago, account, payee, amount, category]
const ONCE = [
  [4, 'acct-checking', 'Flight to Bristol, December 23', -11_240, 'Travel'],
  [83, 'acct-savings', 'Quarterly tax estimate', -92_000, 'Taxes'],
]

// ── Practice ──────────────────────────────────────────────────────────────

// [id, statement, question, answer, memory: [days since asked, days it holds, due in]]
const VERBS = [
  ['ser', '“Ser” is for what stays true: who someone is, where they are from, what a thing is made of.', 'Which verb says where you are from, ser or estar?', 'Ser. “Sou de Bristol.”', [6, 9, 3]],
  ['estar', '“Estar” is for how things are just now: moods, weather, where someone is.', 'How do you say “I am at the studio”?', '“Estou no estúdio.”', [4, 4, 0]],
  ['ter', '“Ter” in the first person is “tenho”: tenho, tens, tem, temos, têm.', 'Say “I have a question” in Portuguese.', '“Tenho uma pergunta.”', [12, 30, 18]],
  ['ir', '“Ir” plus an infinitive says what you are going to do.', 'How do you say “I am going to draw”?', '“Vou desenhar.”', [8, 8, 0]],
  ['fazer', '“Fazer” in the first person is “faço”.', 'What is “I make” from “fazer”?', '“Faço.”', [3, 3, 0]],
  ['poder', '“Poder” asks politely: “Pode dizer-me…?”', 'How do you politely ask someone to tell you something?', '“Pode dizer-me…?”', [5, 12, 7]],
  ['querer', '“Queria” is the gentle way to order: “Queria um café.”', 'How do you order a coffee gently?', '“Queria um café, por favor.”', [2, 14, 12]],
  ['saber', '“Saber” is knowing a fact or a skill; “conhecer” is knowing a person or a place.', 'Which verb do you use for knowing a city?', '“Conhecer.”', [9, 7, -2]],
  ['ficar', '“Ficar” can mean to stay, to be located, or to become.', 'Name two meanings of “ficar”.', 'To stay, to be located, or to become.'],
  ['vir', '“Vir” is to come: venho, vens, vem, vimos, vêm.', 'What is “I come” from “vir”?', '“Venho.”'],
]
const PAPER = [
  ['cold', 'Cold pressed paper has a light tooth and takes washes well.', 'What is cold pressed paper good for?', 'Washes, and line work that wants a little texture.', [7, 16, 9]],
  ['weight', 'At 300 gsm, watercolor paper can usually be painted without stretching.', 'From what weight can you usually skip stretching?', 'About 300 gsm.', [10, 10, 0]],
  ['grain', 'Paper folds more cleanly along the grain than across it.', 'Which way should a card fold?', 'Along the grain.', [5, 20, 15]],
  ['lightfast', 'Lightfast ink keeps its color in daylight; dye inks often fade.', 'Why choose a pigment ink for a print?', 'It is more lightfast, so it fades less.', [14, 24, 10]],
  ['bleed', 'A print file needs 3 mm of bleed beyond the trim.', 'How much bleed does a print file need?', '3 mm beyond the trim.', [4, 4, 0]],
  ['black', 'A rich black mixes some color into the black so that large areas do not look gray.', 'Why add color to a large black area in print?', 'Plain black can look gray; a rich black looks deep.'],
]

// ── Trackers ──────────────────────────────────────────────────────────────

// Days without a vitamin D capsule, and evenings asleep by 11:30, counted
// back from today. Runs fall on Mondays, Wednesdays and Saturdays.
const MISSED = [6, 15]
const EARLY_NIGHTS = [3, 4, 7, 10, 11, 14, 17, 18, 21, 24, 25]

// ── Glue ──────────────────────────────────────────────────────────────────

function healthGlue(D) {
  const clock = (day, h, m) => at(day, h, m)
  const offset = (t) => -new Date(t).getTimezoneOffset()

  buildFoods = () => {
    foods = D.FOODS.map(([id, name, kcal, p, c, f, fiber, unit, grams, extra]) => {
      const made = food(id, name, nutrients(kcal, p, c, f, { fiberG: fiber }), [{ name: unit, grams }], false)
      // A little of everything, so no vitamin reads as a flat zero.
      const share = Math.min(2, 0.4 + kcal / 150)
      const usual = { vitamin_a_ug: 45, vitamin_c_mg: 4, vitamin_e_mg: 0.8, vitamin_k_ug: 9, thiamin_mg: 0.08, riboflavin_mg: 0.09, niacin_mg: 1.1, vitamin_b6_mg: 0.11, folate_ug: 28, vitamin_b12_ug: 0.18, choline_mg: 22, calcium_mg: 30, iron_mg: 0.7, magnesium_mg: 22, phosphorus_mg: 75, potassium_mg: 160, zinc_mg: 0.6, copper_mg: 0.09, selenium_ug: 5 }
      for (const k of Object.keys(usual)) usual[k] = round(usual[k] * share, 2)
      made.per100g = { ...made.per100g, extra: { ...usual, ...extra } }
      return made
    })
  }

  // A month of meals, each with its photo.
  buildMeals = () => {
    meals = []
    const days = seedDays().slice(-31)
    days.forEach((day, i) => {
      const r = prng(hash(`sam-meals:${day}`))
      const times = { breakfast: 7 * 60 + 45 + Math.floor(r() * 20), lunch: 13 * 60 + Math.floor(r() * 40), snack: 16 * 60 + Math.floor(r() * 50), dinner: 19 * 60 + 45 + Math.floor(r() * 40) }
      // Today's breakfast is eggs; the rest of the week takes turns.
      const n = i + 3
      for (const slot of ['breakfast', 'lunch', 'snack', 'dinner']) {
        if (slot === 'snack' && r() > 0.35) continue
        const list = D.MEALS[slot]
        const [name, ...parts] = list[n % list.length]
        const recipe = { name, parts: parts.map(([id, amount]) => [id, amount, D.FOODS.find((f) => f[0] === id)[7]]) }
        const meal = makeMeal(day, slot, times[slot], recipe)
        if (!meal) continue
        const photo = mockHealthFile(`meal-${day}-${slot}.jpg`, 1_180_000 + Math.floor(r() * 600_000), meal.at)
        meal.photo = photo.id
        // What the plate in the picture holds (`picturesGlue` draws it).
        ;(window.__samPlates ??= {})[photo.name] = parts.map(([id]) => id)
        mockFileUsed(photo.id, { owner: { kind: 'meal', id: meal.id }, title: meal.name, when: meal.at })
        meals.push(meal)
      }
    })
    meals.sort((a, b) => Date.parse(a.at) - Date.parse(b.at))
    for (const meal of meals)
      for (const item of meal.items) {
        const f = foods.find((x) => x.id === item.foodId)
        if (!f) continue
        f.useCount += 1
        if (!f.lastUsed || f.lastUsed < meal.at) f.lastUsed = meal.at
      }
  }

  // Asleep a little late: in bed between a quarter past eleven and midnight.
  const night0 = makeNight
  makeNight = (date) => {
    const night = night0(date)
    const r = prng(hash(`sam-sleep:${date}`))
    const bed = clock(addDays(date, -1), 23, 5) + Math.floor(r() * 50) * MIN
    const wake = clock(date, 6, 55) + Math.floor(r() * 30) * MIN
    const shift = bed - night.bed
    night.segs = night.segs.map((s) => ({ ...s, start: s.start + shift, end: Math.min(s.end + shift, wake) })).filter((s) => s.end > s.start)
    const last = night.segs.at(-1)
    if (last.end < wake) night.segs.push({ stage: 'core', start: last.end, end: wake })
    return { ...night, bed, wake }
  }

  // Runs on Monday, Wednesday and Saturday; a short strength routine on
  // Thursday mornings. The long run was 8 km on Saturday, and never more.
  buildWorkouts = () => {
    workouts = []
    seedDays().forEach((day, i) => {
      const r = prng(hash(`sam-run:${day}`))
      const dow = startOfDay(day).getDay()
      const ago = daysApart(day, TODAY)
      const stampOf = (start, minutes, extra) => {
        const end = start + minutes * MIN
        if (end > NOW) return
        const stamp = iso(end)
        workouts.push({ id: nextId('wk'), start: iso(start), end: stamp, offsetMin: offset(start), indoor: false, source: WATCH, sourceId: 'src-phone', externalId: '', note: '', key: '', hidden: false, createdAt: stamp, updatedAt: stamp, ...extra })
      }
      const long = dow === 6
      if ((long || dow === 1 || dow === 3) && !(ago > 16 && r() < 0.12)) {
        const km = long ? round(Math.max(5.5, 8 - Math.floor(ago / 7) * 0.5), 1) : round(4.8 + r() * 0.4, 2)
        const minutes = Math.round(km * (6.3 + r() * 0.3))
        stampOf(clock(day, long ? 10 : 18, long ? 2 : 32), minutes, {
          activity: 'running', name: long ? 'Long run' : 'Outdoor run', distanceM: round(km * 1000),
          activeEnergyKcal: round(km * 60), totalEnergyKcal: round(km * 60 + minutes * 1.3), elevationUpM: round(30 + r() * 60),
          avgHr: round(144 + r() * 8), maxHr: round(165 + r() * 8), effort: round(5 + (long ? 2 : 1) * r(), 1), route: `route-${i}`,
        })
      }
      if (dow === 4) {
        const start = clock(day, 7, 20)
        const line = (exercise, name, reps, k) => ({ exercise, name, note: '', sets: [0, 1, 2].map((n) => ({ reps, weightKg: null, seconds: null, metres: null, rpe: null, kind: 'working', doneAt: iso(start + (k * 6 + n * 2 + 2) * MIN) })) })
        const more = Math.max(0, 3 - Math.floor(ago / 7))
        stampOf(start, 20, {
          activity: 'strength_training', name: 'Strength for running', indoor: true, source: TYPED, sourceId: null,
          activeEnergyKcal: 95, totalEnergyKcal: 130, avgHr: 108, maxHr: 132, effort: 5,
          exercises: [line('Bodyweight_Squat', 'Bodyweight Squat', 12 + more, 0), line('Standing_Calf_Raises', 'Standing Calf Raises', 14 + more, 1), line('Pushups', 'Pushups', 8 + more, 2)],
        })
      }
    })
    workouts.sort((a, b) => Date.parse(a.start) - Date.parse(b.start))
  }

  const samples0 = buildSamples
  buildSamples = () => {
    samples0()
    for (const m of ['weight', 'body_fat', 'bmi', 'height', 'blood_pressure_systolic', 'blood_pressure_diastolic']) samples.delete(m)
    for (const day of seedDays()) {
      if (startOfDay(day).getDay() !== 0) continue
      const r = prng(hash(`sam-weight:${day}`))
      const kg = round(64.3 + (r() - 0.5) * 0.7, 1)
      put('weight', clock(day, 8, 30), 0, kg, PHONE)
      put('bmi', clock(day, 8, 30), 0, round(kg / (1.71 * 1.71), 1), PHONE)
    }
    put('height', clock(seedDays()[0], 8, 0), 0, 1.71, PHONE)
    const resting = samples.get('resting_heart_rate') ?? []
    for (const s of resting.slice(-3)) s.v = 58
  }

  buildGlucose = () => {}

  buildMedications = () => {
    const started = `${TODAY.slice(0, 4)}-11-14`
    const stamp = iso(at(started, 9))
    medications = [{
      id: 'med-vitd', name: 'Vitamin D3', kind: 'supplement', form: 'capsule', strength: '1000 IU', dose: 1, doseUnit: 'capsule',
      schedule: { type: 'daily', times: ['08:00:00'] }, rules: [{ type: 'withFood', minutes: 30 }], tags: [],
      contents: { kcal: 0, proteinG: 0, carbsG: 0, fatG: 0, extra: { vitamin_d_ug: 25 } },
      status: 'active', started, stopped: null, stopReason: '', history: [{ on: started, dose: 1, strength: '1000 IU', note: 'Started after the blood test' }],
      conditionIds: ['cond-vitd'], prescriber: 'Dr. Costa', pharmacy: 'Farmácia da Graça',
      supply: { remaining: 67, refillDays: 10, lastRefill: started }, remind: true, codes: [], sourceNames: [],
      notes: 'With breakfast. Test again in February.', sortOrder: 0, createdAt: stamp, updatedAt: stamp,
    }]
  }

  buildDoses = () => {
    doses = []
    for (const day of seedDays()) {
      for (const due of dueTimes(medications[0], day)) {
        if (due > NOW - 10 * MIN) continue
        const missed = D.MISSED.includes(daysApart(day, TODAY))
        const when = iso(due + (missed ? 0 : 5 * MIN))
        doses.push({ id: nextId('dose'), medicationId: 'med-vitd', scheduledAt: iso(due), at: when, status: missed ? 'missed' : 'taken', amount: null, origin: missed ? 'reminder' : 'manual', note: '', key: '', hidden: false, createdAt: when, updatedAt: when })
      }
    }
  }

  buildCare = () => {
    const year = Number(TODAY.slice(0, 4))
    const now = `${year}-11-12`
    const before = `${year - 1}-11-18`
    const stamp = iso(at(now, 12))
    conditions = [{
      id: 'cond-vitd', name: 'Low vitamin D', template: null, status: 'active', diagnosed: now, codes: [],
      plan: { watch: [{ type: 'lab', code: '1989-3' }], targets: [], labs: [{ code: '1989-3', name: '25-hydroxy vitamin D', everyDays: 90, afterChangeTag: '' }], medRules: {}, trackerIds: [], templateVersion: 1 },
      notes: '18 ng/mL in November. One capsule a day, then test again in February.', createdAt: stamp, updatedAt: stamp,
    }]
    allergies = []
    const docs = [['doc-nov12', 'Blood test, November', now, 'blood-test-november.pdf'], ['doc-checkup', `Yearly checkup, ${year - 1}`, before, 'yearly-checkup.pdf']]
    labs = []
    for (const [n, b] of D.BLOOD.entries()) {
      const [code, name, value, unit, low, high, panel, old] = b
      for (const [v, date, doc] of [[value, now, 'doc-nov12'], [old, before, 'doc-checkup']])
        labs.push(lab(`lab-${doc}-${n}`, code, name, v, unit, low, high, daysApart(date, TODAY), { panel, documentId: doc, origin: 'extracted', lab: 'Laboratório do Largo' }))
    }
    documents = docs.map(([id, title, date, fileName]) => {
      const when = iso(at(date, 12))
      const f = mockHealthFile(fileName, 164_000, when)
      return {
        id, title, kind: 'labReport', date, provider: 'Laboratório do Largo',
        files: [{ file: f.id, name: f.name, mime: f.mime, size: f.size }],
        text: D.BLOOD.map((b) => `${b[1]} ${id === 'doc-nov12' ? b[2] : b[7]} ${b[3]}`).join('\n'),
        fhir: [], extraction: 'done', extractionError: '', pendingLabs: [], conditionIds: id === 'doc-nov12' ? ['cond-vitd'] : [],
        externalId: '', notes: id === 'doc-nov12' ? 'Vitamin D is low. Everything else is in range.' : '', createdAt: when, updatedAt: when,
      }
    })
    for (const d of documents) usePages(d)
  }

  buildMind = () => {
    const entry = (daysAgo, hour, kind, note = '') => {
      const when = iso(at(addDays(TODAY, -daysAgo), hour))
      mindEntries.push({ id: nextId('entry'), at: when, offsetMin: 0, kind, note, createdAt: when, updatedAt: when })
    }
    // The notes name days, so they stay on them when a lesson is set later.
    const later = daysApart(`${TODAY.slice(0, 4)}-12-07`, TODAY)
    for (const [ago, valence, feelings, about, note] of D.MOODS) entry(ago + later, 21, { type: 'mood', valence, feelings, about, momentary: false }, note)
    for (const ago of [9, 37]) {
      entry(ago, 9, { type: 'checkin', instrument: 'phq9', answers: [0, 0, 1, 1, 0, 0, 0, 0, 0], score: 2, needsSupport: false })
      entry(ago, 9, { type: 'checkin', instrument: 'gad7', answers: [1, 0, 1, 0, 0, 0, 0], score: 2, needsSupport: false })
    }
    entry(5, 19, { type: 'pain', region: 'knee', side: 'left', intensity: 2, quality: 'ache' }, 'After the hill on the way home.')
    mindEntries.sort((a, b) => a.at.localeCompare(b.at))
  }

  // Three check-ins, four weeks apart; the next is due on December 21.
  buildBodyCheckins = () => {
    bodyCheckins.length = 0
    const sizes = (legs) => ({ chest: 0, back: 0, shoulders: 0, arms: 0, forearms: 0, waist: 0, glutes: legs, thighs: legs, calves: legs })
    for (const [ago, fat, legs, waist, thigh, summary] of [
      [70, 24, 0, 0.77, 0.535, 'The first check-in, to compare the next ones against.'],
      [42, 23.5, 0.03, 0.765, 0.54, 'Legs look a little firmer than in September.'],
      [14, 23, 0.06, 0.76, 0.545, 'Calves and thighs are a touch stronger. The rest is steady.'],
    ]) {
      const t = at(addDays(TODAY, -ago), 8, 30)
      const stamp = iso(t)
      const id = nextId('bodyCheckin')
      const photo = mockHealthFile(`body-front-${ago}.jpg`, 1_420_000, stamp)
      bodyCheckins.push({ id, at: stamp, offsetMin: offset(t), source: 'photos', photos: [{ file: photo.id, view: 'front' }], bodyFatPct: fat, sizes: sizes(legs), summary, note: '', createdAt: stamp, updatedAt: stamp })
      mockFileUsed(photo.id, { owner: { kind: 'bodyCheckin', id }, title: summary, when: stamp })
      put('waist_circumference', t, 0, waist, TYPED)
      put('thigh_circumference', t, 0, thigh, TYPED)
    }
  }

  // No scan, and no sex or birth date filled in, so no ranges are drawn.
  composition = (date) => {
    const last = bodyCheckins.at(-1)
    const when = last.at
    return {
      on: date,
      bodyFat: { value: last.bodyFatPct, at: when, source: 'checkin', device: '', previous: 23.5 },
      waistToHeight: { value: 0.44, at: when, source: 'worked', device: '' },
      suggested: {},
      gaps: ['sex', 'birthDate'],
    }
  }

  readiness = (date) => ({
    date,
    score: 74,
    parts: [
      { key: 'hrv', label: 'HRV', value: 48, baseline: 47, unit: 'ms', score: 72 },
      { key: 'resting_hr', label: 'Resting heart rate', value: 58, baseline: 59, unit: 'bpm', score: 74 },
      { key: 'sleep', label: 'Sleep', value: 79, baseline: 77, unit: 'score', score: 79 },
    ],
  })

  const sources0 = buildSources
  buildSources = () => {
    sources0()
    Object.assign(settings.goals, { moveKcal: 400, exerciseMin: 30, standHours: 10, steps: 8000, sleepHours: 8 })
    Object.assign(settings.nutrition, { kcal: 2100, proteinG: 80, carbsG: 260, fatG: 75, fiberG: 30, carbsPerMealG: 0 })
    settings.profile.heightCm = 171
    settings.mind.checkins = true
    settings.priority = [WATCH, PHONE]
    const heard = iso(NOW - 12 * MIN)
    sources = [{
      id: 'src-phone', connector: 'appleHealth', name: 'Sam’s phone', paused: false, tokenId: 'mock-phone-pairing',
      status: { lastReceivedAt: heard, newestSampleAt: heard, lastError: '', needsSignIn: false, samplesTotal: 38_214, automations: [], devices: [WATCH, PHONE] },
      createdAt: iso(NOW - 70 * DAY), updatedAt: heard,
    }]
  }
  // No brand is named for where the data comes from.
  for (let i = CONNECTOR_INFOS.length - 1; i >= 0; i--) if (['libre', 'libreView', 'healthAutoExport', 'appleExport'].includes(CONNECTOR_INFOS[i].id)) CONNECTOR_INFOS.splice(i, 1)
  for (const c of CONNECTOR_INFOS) if (c.id === 'appleHealth') Object.assign(c, { name: 'Phone and watch', describe: 'Phone and watch (the app on your phone)' })
}

// The demo draws every photo as a landscape and every PDF as a sample page.
// Sam's plates, check-in photos and lab reports are drawn here instead.
function picturesGlue(D) {
  const FOOD_LOOK = {
    'f-porridge': ['#e3cfa4', 62], 'f-pear': ['#c6cf5a', 30], 'f-orange': ['#f0952b', 32], 'f-bread': ['#c98f4e', 36], 'f-cheese': ['#f7f1e1', 30], 'f-tomato': ['#cf4632', 26],
    'f-egg': ['#fbf6e8', 32], 'f-yogurt': ['#f6f3ea', 46], 'f-caldo': ['#8fae5c', 60], 'f-sardine': ['#8d97a0', 44], 'f-potato': ['#e8c66f', 36], 'f-salad': ['#6e9d45', 42],
    'f-stew': ['#b9743a', 60], 'f-rice': ['#d9704a', 48], 'f-lentil': ['#a9743f', 60], 'f-pasta': ['#ecd07c', 60], 'f-fish': ['#d8c9ae', 46], 'f-greens': ['#3f7a3a', 40],
    'f-nata': ['#e5a93c', 42], 'f-coffee': ['#8a5a3b', 34], 'f-walnut': ['#8b6239', 24],
  }
  const svg = (w, h, body) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`)}`
  const plate = (foods, seed) => {
    const rnd = prng(hash(seed))
    let out = `<rect width="480" height="360" fill="hsl(${24 + rnd() * 14} 34% ${48 + rnd() * 12}%)"/><circle cx="244" cy="188" r="158" fill="#000" opacity=".16"/><circle cx="240" cy="180" r="156" fill="#f4f1ea"/><circle cx="240" cy="180" r="122" fill="#fbf9f4"/>`
    foods.forEach((id, i) => {
      const [color, size] = FOOD_LOOK[id] ?? ['#b9a27a', 40]
      const a = (i / foods.length) * 2 * Math.PI + rnd()
      const d = foods.length > 1 ? 58 : 0
      const x = 240 + Math.cos(a) * d
      const y = 180 + Math.sin(a) * d
      for (let k = 0; k < 6; k++) out += `<ellipse cx="${x + (rnd() - 0.5) * size}" cy="${y + (rnd() - 0.5) * size}" rx="${size * (0.45 + rnd() * 0.3)}" ry="${size * (0.35 + rnd() * 0.25)}" transform="rotate(${rnd() * 180} ${x} ${y})" fill="${color}" opacity="${0.75 + rnd() * 0.25}"/>`
      if (id === 'f-egg') out += `<circle cx="${x}" cy="${y}" r="13" fill="#f2b32c"/>`
    })
    return svg(480, 360, out)
  }
  const person = () => svg(360, 480, '<rect width="360" height="480" fill="#d9d4cb"/><rect y="400" width="360" height="80" fill="#b59a7c"/><g fill="#4b5563"><circle cx="180" cy="92" r="34"/><path d="M180 132c-46 0-62 22-68 58l-14 86c-2 14 18 18 21 4l17-78 4 62-10 154c-1 18 27 19 29 2l15-128h12l15 128c2 17 30 16 29-2l-10-154 4-62 17 78c3 14 23 10 21-4l-14-86c-6-36-22-58-68-58z"/></g>')
  const pdf = (lines) => {
    const clean = (t) => t.normalize('NFD').replace(/[^\x20-\x7e]/g, '').replace(/[()\\]/g, ' ')
    const content = lines.map(([text, size, y, x = 64]) => `BT /F1 ${size} Tf ${x} ${y} Td (${clean(text)}) Tj ET`).join('\n')
    const objects = ['<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>', `<< /Length ${content.length} >>\nstream\n${content}\nendstream`, '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>']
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
  const report = (title, date, column) => pdf([
    ['Laboratorio do Largo', 20, 730], [title, 13, 706], [`Sam Weatherby. Collected ${date}.`, 11, 688],
    ['Test', 10, 652], ['Result', 10, 652, 300], ['Reference', 10, 652, 420],
    ...D.BLOOD.flatMap((b, i) => {
      const y = 628 - i * 24
      const [, name, , unit, low, high] = b
      const range = low === null ? `under ${high}` : high === null ? `over ${low}` : `${low} to ${high}`
      return [[name, 11, y], [`${b[column]} ${unit}`, 11, y, 300], [range, 11, y, 420]]
    }),
  ])
  const was = mockFileUrl
  mockFileUrl = (id) => {
    const name = db().files.find((f) => f.id === id)?.name ?? ''
    const year = new Date().getFullYear()
    if (window.__samPlates?.[name]) return plate(window.__samPlates[name], name)
    if (/^body-front-/.test(name)) return person()
    if (name === 'blood-test-november.pdf') return report('Blood test', `November 12, ${year}`, 2)
    if (name === 'yearly-checkup.pdf') return report('Yearly checkup', `November 18, ${year - 1}`, 7)
    return was(id)
  }
}

function trackersGlue() {
  const demo = new Set(['t-walk', 't-vitd', 't-head', 't-run', 't-read', 't-ship-time', 't-drink', 't-books', 't-marathon-km', 't-marathon-tasks', 't-evening', 't-pace'])
  for (let i = trackers.length - 1; i >= 0; i--) if (demo.has(trackers[i].id)) trackers.splice(i, 1)
  const add = (t) => { if (!trackers.some((x) => x.id === t.id)) trackers.push(t) }
  add(tracker('t-run', 'Run', 'amount', 'run', '#0284c7', { unit: 'min', defaultValue: 30, onCalendar: true, sortOrder: 0, purpose: { type: 'goal', id: 'goal-run' } }))
  add(tracker('t-vitd', 'Vitamin D', 'dose', 'tablet', '#f59e0b', { unit: 'iu', defaultValue: 1000, sortOrder: 1, purpose: { type: 'area', id: 'area-health' } }))
  add(tracker('t-asleep', 'Asleep by 11:30', 'check', 'dot', '#4f46e5', { sortOrder: 2, purpose: { type: 'goal', id: 'goal-sleep' } }))
}

function readingsGlue(D) {
  readings.length = 0
  const push = (trackerId, ago, value, hour) => {
    const d = new Date()
    d.setDate(d.getDate() - ago)
    const localDate = isoDate(d)
    d.setHours(hour, (readings.length * 7) % 60, 0, 0)
    // Nothing is recorded after now.
    if (d.getTime() > Date.now()) return
    const stamp = d.toISOString()
    readings.push({ id: `r-${readings.length}`, journalId: 'j-daily', trackerId, entryId: null, localDate, at: stamp, tz: Intl.DateTimeFormat().resolvedOptions().timeZone, value, note: '', createdAt: stamp, updatedAt: stamp })
  }
  const capsules = new Date(`${new Date().getFullYear()}-11-14T00:00`)
  for (let ago = 0; ago <= 30; ago++) {
    const d = new Date()
    d.setDate(d.getDate() - ago)
    const dow = d.getDay()
    if (dow === 6) push('t-run', ago, 50 - Math.floor(ago / 7) * 2, 10)
    if (dow === 1 || dow === 3) push('t-run', ago, 31 + (ago % 4), 18)
    if (d >= capsules && !D.MISSED.includes(ago)) push('t-vitd', ago, 1000, 8)
    if (D.EARLY_NIGHTS.includes(ago)) push('t-asleep', ago, 1, 23)
  }
}

function screenGlue(D) {
  const catId = (k) => `screen-cat-${k}`
  seeded = true
  categories.length = 0
  D.SCREEN_CATEGORIES.forEach(([k, name, color], i) => categories.push({ id: catId(k), name, color, builtin: '', sortOrder: i, createdAt: SEEDED_AT, updatedAt: SEEDED_AT }))
  labels.length = 0
  for (const [id, name, cat] of D.SCREEN_APPS) labels.push(label({ id: `screen-app-${id}`, key: `app:${id}`, kind: 'app', name, category: catId(cat) }))
  for (const [host] of D.SITES) labels.push(label({ id: `screen-app-${host.split('.')[0]}`, key: `site:${registrable(host)}`, kind: 'site', category: catId(host.startsWith('papelaria') ? 'admin' : 'reading') }))
  BROWSERS.add('browser')

  spans = []
  spanCount = 0
  const today = todayIso()
  for (let back = 29; back >= 0; back--) {
    const date = addDays(today, -back)
    const rnd = prng(hash(`sam-screen/${date}`))
    const dow = startOfDay(date).getDay()
    const midnight = startOfDay(date).getTime()
    // [from, to, at the drawing desk?] in minutes after midnight.
    const sessions = dow === 0 || dow === 6
      ? [[11 * 60 + 30, 13 * 60 + 40, false], [20 * 60, 21 * 60 + 10, false]]
      : [[7 * 60 + 48, 8 * 60 + 22, false], [9 * 60 + 30, 12 * 60 + 30, true], [14 * 60 + 15, 16 * 60 + 20, true], [20 * 60 + 40, 21 * 60 + 20 + Math.round(rnd() * 25), false]]
    for (const [from, to, desk] of sessions) {
      const end = midnight + to * MINUTE
      let at = midnight + from * MINUTE
      while (at < end) {
        const [id, name, , lo, hi, , , titles] = pick(D.SCREEN_APPS, (a) => a[desk ? 5 : 6], rnd)
        const len = Math.round((lo + rnd() * (hi - lo)) * 60) * SECOND
        const stop = Math.min(at + len, end)
        const span = { device: 'laptop', collector: 'x11', kind: 'app', app: id, name, host: '', title: titles[Math.floor(rnd() * titles.length)] ?? '', start: at, end: stop }
        if (id === 'browser') {
          const [host, title] = D.SITES[Math.floor(rnd() * D.SITES.length)]
          // The site claims half; the rest of the visit counts as Browser.
          pushSpan({ device: 'laptop', collector: 'browser', kind: 'site', app: 'browser', name: '', host, title, start: at, end: at + (stop - at) / 2 })
        }
        pushSpan(span)
        at = stop + Math.round(rnd() * (rnd() < 0.9 ? 40 : 600)) * SECOND
      }
    }
  }
  spans.sort((a, b) => a.start - b.start)
  settings.limits = [{ id: 'evening-browser', name: 'Browser in the evening', sites: D.SITES.map((s) => s[0]), enabled: true, dailyMinutes: 60, sessionMinutes: null, sessionsPerDay: null, cooldownMinutes: null, days: [], windowStart: '19:00', windowEnd: '23:30' }]
  shell.device = 'laptop'
  // No desktop's or browser's name on the recording page.
  const status0 = shellStatus
  shellStatus = () => {
    const now = status0()
    return { ...now, backend: 'x11', extension: null, clients: [{ collector: 'Browser', lastSeen: now.clients[0].lastSeen }] }
  }
}

function moneyGlue(D) {
  const rename = { Paycheck: 'Client work', 'Other income': 'Print sales', 'Home improvement': 'Studio rent', Electronics: 'Art supplies' }
  // A category keeps the id of its starter name, whatever it is renamed to.
  const id = (name) => cat(Object.keys(rename).find((was) => rename[was] === name) ?? name)
  const budgets = { 'Rent & mortgage': 95_000, 'Studio rent': 22_000, 'Public transit': 4_000, Utilities: 12_000, Groceries: 30_000, Restaurants: 12_000, Coffee: 4_000, 'Art supplies': 10_000, Subscriptions: 4_000 }
  for (const c of categories) {
    c.name = rename[c.name] ?? c.name
    c.budget = budgets[c.name] ?? null
  }

  links.length = 1
  links[0].link.name = D.BANK
  links[0].link.provider.institutionId = 'ins_miradouro'
  accounts.length = 0
  D.ACCOUNTS.forEach(([id, name, officialName, mask, kind, subtype, balance], i) => accounts.push(account({
    id, name, officialName, mask, kind, subtype, balance, currency: 'EUR', sortOrder: i,
    ...(id === 'acct-cash' ? {} : { linkId: LINK_HARBOR, providerAccountId: `miradouro-${mask}`, available: kind === 'credit' ? 250_000 - balance : balance, balanceAt: new Date(Date.now() - 2 * HOUR).toISOString() }),
    ...(kind === 'credit' ? { limit: 250_000 } : {}),
  })))

  txns.length = 0
  txnCount = 0
  const add = (accountId, date, payee, amount, category, note = '') => addTxn({ accountId, date, payee, amount, category: id(category), by: byPerson, note, origin: accountId === 'acct-cash' ? 'manual' : 'bank' })
  for (let ago = 500; ago >= 0; ago--) {
    const day = addDays(TODAY, -ago)
    const dom = Number(day.slice(8, 10))
    for (const [d, acct, payee, amount, category] of D.MONTHLY) if (d === dom) add(acct, day, payee, amount, category)
    for (const [every, first, acct, category, ...payees] of D.SPENDING) {
      if (ago < first || (ago - first) % every) continue
      // Picked by the day, so the shops never look like standing payments.
      const [payee, amount] = payees[between(`${category}${day}`, 0, payees.length - 1)]
      add(acct, day, payee, amount + between(`${payee}${day}`, -90, 90), category)
    }
    for (const [when, payee, amount, category, note] of D.INCOME) if (when === ago) add('acct-checking', day, payee, amount, category, note)
    for (const [when, acct, payee, amount, category] of D.ONCE) if (when === ago) add(acct, day, payee, amount, category)
    // Older work: paid on no fixed day, so none of it looks like a salary.
    if (ago > 50 && ago % 23 === 4) add('acct-checking', day, ago % 3 ? 'Harbor Editions' : 'Osei Maps', 90_000 + between(day, 0, 80_000), 'Client work')
    if (ago > 50 && ago % 17 === 9) add('acct-checking', day, 'Print shop payout', between(day, 12_000, 26_000), 'Print sales')
    // The card is paid off each month.
    if (dom === 24) {
      add('acct-checking', day, 'Card payment', -24_000, 'Credit card payment')
      add('acct-card', day, 'Card payment, thank you', 24_000, 'Credit card payment')
    }
  }

  snapshots.length = 0
  let day = addDays(TODAY, -728)
  while (weekday(day) !== 1) day = addDays(day, 1)
  for (; day < TODAY; day = addDays(day, 7)) {
    const weeks = Math.round(daysApart(day, TODAY) / 7)
    snapshots.push(
      { accountId: 'acct-checking', day, balance: 324_018 - weeks * 900 + between(`chk${day}`, -18_000, 18_000) },
      { accountId: 'acct-savings', day, balance: 286_000 - (weeks % 13) * 6_800 - Math.floor(weeks / 13) * 1_500 + 40_000 },
      { accountId: 'acct-card', day, balance: between(`card${day}`, 16_000, 28_000) },
      { accountId: 'acct-cash', day, balance: 4_500 + between(`cash${day}`, -2_000, 3_000) },
    )
  }

  rules.length = 0
  for (const [i, [text, name]] of [['Mercado da Graça', 'Groceries'], ['Café da Graça', 'Restaurants'], ['Papelaria Central', 'Art supplies'], ['Tidewick Press', 'Client work'], ['Ledgerly', 'Subscriptions']].entries())
    rules.push(rule({ id: `rule-${i}`, text, category: id(name), sortOrder: i }))
  marks.clear()
  for (const s of ['Lumen TV', 'Tidepool', 'Ledgerly Solo', 'Folio Pro']) marks.set(subscriptionKey(s, 'EUR'), { verdict: 'confirmed', on: addDays(TODAY, -90) })
  for (const s of ['Studio share, Rua da Fonte', 'Lisbon Transit']) marks.set(subscriptionKey(s, 'EUR'), { verdict: 'dismissed', on: addDays(TODAY, -90) })
  SYNC_SCRIPT.length = 0
  SYNC_SCRIPT.push(['Padaria Clara', -640, ''], ['Mercearia Sol', -1_240, ''])
}

// Sam owns no shares.
function stocksGlue() {
  book.length = 0
}

function practiceGlue(D) {
  seed = () => {
    const today = todayIso()
    const topics = [
      topic('verbs', 'Portuguese verbs', 'Order, ask and chat in the neighborhood without switching to English.', [], { purpose: { type: 'area', id: 'area-home' } }),
      topic('paper', 'Paper and ink', 'Choose paper and ink for a job and say why.', [], { purpose: { type: 'area', id: 'area-studio' } }),
    ]
    const cards = (list, of) => list.map(([id, statement, ask, answer, memory]) =>
      seedCard(today, { id: `${of}-${id}`, topic: of, statement, memory, age: memory ? 40 : 2, ask: [[ask, answer]] }))
    return { topics, items: [...cards(D.VERBS, 'verbs'), ...cards(D.PAPER, 'paper')], counter: 100 }
  }
}

// ──────────────────────────────────────────────────────────────────────────

/** This part of Sam's life, as `index.mjs` gathers it. */
export const part = (o = {}) => {
  const run = (glue, data = {}) => `\n;(${glue})(${JSON.stringify(data)});\n`
  return {
    append: {
      'mock-health.ts': run(healthGlue, { FOODS, MEALS, BLOOD, MOODS, MISSED }),
      'mock-db.ts': run(trackersGlue),
      'mock-files.ts': run(picturesGlue, { BLOOD }),
      'mock-tracking.ts': run(readingsGlue, { MISSED, EARLY_NIGHTS }),
      'mock-screentime.ts': run(screenGlue, { SCREEN_CATEGORIES, SCREEN_APPS, SITES }),
      'mock-money.ts': run(moneyGlue, { BANK, ACCOUNTS, MONTHLY, SPENDING, INCOME, ONCE }),
      'mock-stocks.ts': run(stocksGlue),
      'mock-practice.ts': run(practiceGlue, { VERBS, PAPER }),
    },
    answers: {},
    // The watch and the phone go by plain names, not by their makers'.
    rewrites: [
      ["Sam's Apple Watch", 'Sam’s watch', /mock-health/],
      [/^(['"])iPhone\1$/, '$1Sam’s phone$1', /mock-health/],
    ],
  }
}
