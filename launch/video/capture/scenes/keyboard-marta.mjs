// The keyboard scene's pictures: Sam asks Jatayu's own Android keyboard
// whether Friday is free, puts the answer in and sends it. The phone's own
// pictures (1080x2400) go to public/shots/keyboard, with where the finger lands.
// The keyboard is dark by itself at night. The rig's messaging app has no dark
// theme, so a copy of the rig with one is built and installed for this shoot.
//
//   node capture/scenes/keyboard-marta.mjs     (a phone already on is left on)

import { execFileSync } from 'node:child_process'
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { ON_SCREEN } from '../../src/captions.ts'
import { openKeyboard } from '../keyboard.mjs'
import { phone } from './lesson-keyboard.mjs'

const OUT = fileURLToPath(new URL('../../public/shots/keyboard', import.meta.url))
const ASK = 'Am I free on Friday morning?' // s05_friday, word for word
mkdirSync(OUT, { recursive: true })

/** The rig's APK again, with the messaging app's colours turned dark. */
function darkApp() {
  const here = fileURLToPath(new URL('../phone-rig', import.meta.url))
  const repo = fileURLToPath(new URL('../../../..', import.meta.url))
  const work = join(homedir(), '.cache/jatayu-film4/work/keyboard')
  const rig = join(work, 'rig')
  const out = join(work, 'rig-build')
  rmSync(rig, { recursive: true, force: true })
  cpSync(here, rig, { recursive: true })
  const patch = (file, ...changes) => {
    let text = readFileSync(join(rig, file), 'utf8')
    for (const [from, to] of changes) {
      if (!text.includes(from)) throw new Error(`${file} no longer has "${from}"`)
      text = text.replaceAll(from, to)
    }
    writeFileSync(join(rig, file), text)
  }
  patch('build.gradle.kts', ['File(System.getProperty("user.home"), ".cache/jatayu-lessons/keyboard-rig/build")', `File("${out}")`])
  patch('app/build.gradle.kts', ['rootDir.resolve("../../../../crates")', `File("${join(repo, 'crates')}")`])
  const colour = (name, from, to) => [`private val ${name} = 0xFF${from}.toInt()`, `private val ${name} = 0xFF${to}.toInt()`]
  patch(
    'app/src/main/java/app/jatayu/rig/StageActivity.kt',
    colour('ink', '1E1D1B', 'ECEAE6'),
    colour('quiet', '6D6963', '9C98A0'),
    colour('line', 'E7E4DF', '26262C'),
    colour('accent', '2F6B5E', '8CC9B9'),
    colour('mine', 'DCEBE6', '21483F'),
    colour('theirs', 'F1F0ED', '2A2A31'),
    ['root = column().apply { setBackgroundColor(Color.WHITE) }', 'root = column().apply { setBackgroundColor(0xFF121216.toInt()) }'],
    ['0xFFC7C3BC.toInt() else accent', '0xFF3A3A42.toInt() else 0xFF2F6B5E.toInt()'],
  )
  patch(
    'app/src/main/res/values/styles.xml',
    ['Theme.Material.Light.NoActionBar', 'Theme.Material.NoActionBar'],
    ['@android:color/white', '#121216'],
    ['<item name="android:windowLightStatusBar">true', '<item name="android:windowLightStatusBar">false'],
    ['<item name="android:windowLightNavigationBar">true', '<item name="android:windowLightNavigationBar">false'],
  )
  execFileSync('bash', ['-c', '. "$0/scripts/android-env.sh" && "$0/crates/jatayu-app/gen/android/gradlew" -p "$1" --project-cache-dir "$2/gradle" --no-daemon --offline -q :app:assembleDebug', repo, rig, out], { stdio: 'inherit' })
  return join(out, 'app/outputs/apk/debug/app-debug.apk')
}

const apk = darkApp()
const messages = [
  { text: 'The harbour spread is lovely.' },
  { me: true, text: 'Thank you! The lighthouse is next.' },
  { text: ON_SCREEN.keyboardMessage },
]
const k = await openKeyboard({ name: `${ON_SCREEN.keyboardFrom} Quintela`, note: 'Tinta Press', day: 'Wednesday 16:40', clock: '1640', messages })

try {
  execFileSync(join(process.env.ANDROID_HOME || join(homedir(), 'Android/Sdk'), 'platform-tools/adb'), ['-s', `emulator-${process.env.JL_PHONE_PORT || 5580}`, 'install', '-r', '-t', '-g', apk], { stdio: 'ignore', timeout: 180000 })
  // Stopped first, or the new install comes up with no keyboard at all.
  await phone('cmd uimode night yes >/dev/null; am force-stop app.jatayu.rig')
  await phone('ime enable app.jatayu.rig/app.jatayu.phone.JatayuKeyboardService >/dev/null; ime set app.jatayu.rig/app.jatayu.phone.JatayuKeyboardService >/dev/null')
  k.kind = undefined
  await k.messages({ name: `${ON_SCREEN.keyboardFrom} Quintela`, note: 'Tinta Press', day: 'Wednesday 16:40', messages, field: '' })
  // Freshly installed, the app comes up without its keyboard until the field is tapped.
  await k.tap('field')
  await k.ready()
  await k.wait('ask')

  const at = {}
  const shot = async (name) => {
    await k.shot(join(OUT, `${name}.png`), { phone: true })
    console.log(name)
  }
  /** Where something is, in the phone's own pixels. */
  const spot = async (name, what = name) => {
    const r = await k.rect(what)
    const s = 331 / 1080
    at[name] = { x: Math.round((r.x - 474.5) / s), y: Math.round((r.y - 32) / s), w: Math.round(r.w / s), h: Math.round(r.h / s) }
  }

  await shot('idle')
  await spot('ask')
  await spot('field')
  await spot('send')
  await spot('keyboard')
  await k.press('ask')
  await shot('ask-down')
  await k.lift()
  await k.wait('mic')
  await new Promise((r) => setTimeout(r, 1500))
  await k.refresh()
  await shot('listening')
  const words = ASK.split(' ')
  for (let i = 1; i <= words.length; i++) {
    await k.hear(words.slice(0, i).join(' '))
    await shot(`words${i}`)
  }
  await spot('stop', 'mic')
  await k.tap('mic')
  await shot('thinking')
  await k.answer(ON_SCREEN.keyboardAnswer)
  await k.wait('insert')
  await shot('answer')
  await spot('insert')
  await spot('preview')
  await k.press('insert')
  await shot('insert-down')
  await k.lift()
  await k.refresh()
  await shot('inserted')
  await spot('fieldFull', 'field')
  await spot('sendFull', 'send')
  await k.tap('send')
  await new Promise((r) => setTimeout(r, 1500))
  await k.refresh()
  await shot('sent')
  writeFileSync(join(OUT, 'at.json'), JSON.stringify(at, null, 1) + '\n')
} catch (e) {
  console.error(e)
  process.exitCode = 1
} finally {
  await phone('cmd uimode night no >/dev/null')
  await k.close()
  process.exit()
}
