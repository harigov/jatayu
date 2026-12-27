#!/usr/bin/env python3
"""Score for the launch film: ElevenLabs Music with a composition plan whose
sections land on the film's cut points (src/timeline.ts). Writes candidates to
~/.cache/jatayu-launch/music/ and the pick to public/audio/music/<cut>.wav.

  python3 scripts/music.py film [variants]
  python3 scripts/music.py social [variants]
  node scripts/music-fit.mjs            # the picks, laid to the timeline as it is now (`fit`, below)
The key is read from ~/.cache/jatayu-launch/eleven.key and never printed."""
import json, os, subprocess, sys, urllib.request, urllib.error

CACHE = os.path.expanduser('~/.cache/jatayu-launch/music')
OUT = os.path.join(os.path.dirname(__file__), '..', 'public', 'audio', 'music')

GLOBAL_POS = ['cinematic minimal', 'warm felt piano', 'soft analog synth pads', 'gentle pulse',
              'sleek high-end technology film', 'modern ambient', 'hopeful', 'intimate', 'polished mix', 'instrumental']
GLOBAL_NEG = ['vocals', 'choir', 'aggressive drums', 'EDM drop', 'dubstep', 'distorted guitar',
              'busy melody', 'cheesy', 'corporate ukulele', 'whistling']

def sec(name, ms, pos, neg=()):
    return {'section_name': name, 'positive_local_styles': list(pos), 'negative_local_styles': list(neg),
            'duration_ms': int(ms), 'lines': []}

PLANS = {
  # film (v4, Dec 26): open 0, roll 12.37, turn 25.77, sunday 32.63, monday 47.00,
  # browser 71.70, tablet 83.57, health 93.43, keyboard 103.63, thursday 116.17,
  # friday 128.87, home 159.07, close 177.10, end 188.93 s (24-frame crossfades).
  # Slower than v3's. Long sections drop out mid-way, so none is over ~30 s, and
  # section names must not read like song titles (weekday names were refused).
  'film': [
    sec('Dawn', 12370, ['solo felt piano', 'sparse', 'soft warm pad', 'quiet', 'morning light', '84 BPM'], ['percussion']),
    sec('Roll call', 13400, ['soft muted plucked arpeggio enters', 'very light brushed percussion', '84 BPM', 'unhurried', 'gently building', 'continuous']),
    sec('The turn', 6860, ['strings swell into an open major chord', 'percussion drops out', 'suspended breath', 'shimmer']),
    sec('Week one', 14370, ['understated warm groove', 'low steady pulse', '84 BPM', 'soft piano chords', 'no lead melody', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break']),
    sec('Conversation', 24700, ['warm groove continues', 'gentle pulse', 'soft piano and pads', 'subtle evolving textures', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break']),
    sec('Evening', 21730, ['quieter', 'soft felt piano figure', 'warm pads', 'gentle pulse stays', 'continuous', 'never silent'], ['loud', 'silence', 'break']),
    sec('Fresh air', 22740, ['brighter', 'light plucks join', 'gentle forward motion', 'a little more pulse', 'continuous', 'never silent'], ['loud', 'silence', 'break']),
    sec('Afternoon', 12700, ['settles back', 'soft piano chords', 'low steady pulse', 'continuous'], ['loud', 'silence', 'break']),
    sec('Out on a walk', 30200, ['open air lift', 'warm bass', 'airy pads', 'restrained optimism', 'continuous', 'never silent'], ['loud', 'silence', 'break']),
    sec('One home', 18030, ['strips back to solo piano and pad', 'then opens slowly into wide warm strings', 'tender', 'arrival', 'continuous'], ['percussion', 'silence']),
    sec('Close', 11830, ['resolving final cadence', 'warm full chord swell', 'gentle ring out', 'ends on a sustained chord'], ['abrupt ending']),
  ],
  # social (v3): intro + open 0, roll 9.47, turn 17.93, monday 21.40, tuesday 38.53,
  # thursday 44.50, friday 51.13, close 70.60, end 79.27 s
  # lessons (Dec 24): one bed under every lesson, so no part of it may stand
  # out. scripts/lessons.mjs cuts it to length and fades it.
  'lesson': [
    sec('Opening', 9000, ['two warm felt piano chords', 'soft pad opens', 'welcoming'], ['percussion']),
    sec('Bed one', 28000, ['soft muted plucks', 'low steady pulse', 'quiet', 'no lead melody', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break', 'melody']),
    sec('Bed two', 28000, ['same quiet groove', 'soft pads', 'no lead melody', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break', 'melody']),
    sec('Bed three', 28000, ['same quiet groove', 'sparse felt piano notes', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break']),
    sec('Bed four', 28000, ['same quiet groove', 'soft pads', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break', 'melody']),
    sec('Bed five', 28000, ['same quiet groove', 'soft muted plucks', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break', 'melody']),
    sec('Closing', 10000, ['the two felt piano chords return', 'warm', 'gentle ring out'], ['abrupt ending']),
  ],
  'social': [
    sec('Dawn', 9470, ['solo felt piano', 'soft warm pad', 'quiet', 'a gentle sense of arrival'], ['percussion']),
    sec('Roll call', 8460, ['bright plucked arpeggio', 'light percussion', '100 BPM', 'crisp and rhythmic', 'energetic but soft', 'continuous']),
    sec('The turn', 3470, ['swell into open chord', 'shimmer', 'breath']),
    sec('Conversation', 17130, ['warm understated groove', 'low steady pulse', 'soft piano chords', 'continuous', 'never silent'], ['loud', 'busy', 'silence', 'break']),
    sec('Moments', 12600, ['gentle forward motion', 'light plucks', 'brighter', 'continuous'], ['loud', 'silence']),
    sec('The call', 19470, ['open air lift', 'warm bass', 'airy pads', 'restrained optimism', 'continuous'], ['loud', 'silence']),
    sec('Close', 8670, ['resolving final cadence', 'warm chord swell', 'gentle ring out'], ['abrupt ending']),
  ],
}

# Which plan a take was made from, in its file's name.
VERSION = {'film': 'v4', 'social': 'v3', 'lesson': 'v3'}

def post(path, body, raw=False):
    key = open(os.path.expanduser('~/.cache/jatayu-launch/eleven.key')).read().strip()
    req = urllib.request.Request('https://api.elevenlabs.io' + path, data=json.dumps(body).encode(),
                                 headers={'xi-api-key': key, 'content-type': 'application/json'}, method='POST')
    try:
        with urllib.request.urlopen(req, timeout=600) as r:
            return r.read() if raw else json.loads(r.read())
    except urllib.error.HTTPError as e:
        sys.exit(f'HTTP {e.code}: {e.read()[:500]!r}')

# ------------------------------------------------------------------- the fit
#
# The picked take, laid to the film: its sections begin on the scenes they were
# written for, and its last chord lands as the logo arrives (`hit`) and rings
# under the end card, dying away over the whole of it. The take by itself ends
# in a second, before the name and the address are there, and the film felt
# over too soon.
#
# `starts` are where the take's own sections begin that have to stay on a cut
# (in the film the roll call, the turn, Sunday, the workout and the scene at
# home); between them and to the last
# chord it is stretched by the few per cent the timeline has moved since.
# `ring` is where the take holds its last chord by itself (D major in the
# film's, an open A in the social cut's) and `root` the chord's root: what is
# heard there is held on, under the piano's own last note. The film's take drops
# its own ring very low once that note is struck: `lift` brings it back up, dB.
# `level`: how loud the score is laid, LUFS, at its beginning and at its end.
TAKES = {
  'film': {'take': 'film-v4-v1', 'starts': [12.37, 25.77, 32.63, 93.43, 159.07], 'hit': 180.55, 'ring': (181.6, 184.2), 'chord': (2, 6, 9), 'root': 73.42, 'lands': -13.0, 'lift': 11.0, 'level': (-18.5, -17.0)},
  'social': {'take': 'social-v3-v2', 'starts': [9.47, 17.93, 21.40], 'hit': 71.24, 'ring': (71.6, 74.2), 'chord': (9, 4), 'root': 55.0, 'lands': -12.5, 'lift': 0.0},
}
SR = 48000
LAST_LUFS = -26.5   # the ring a second before the end: `lands` is how loud it is as it lands
GONE = 1.0          # the last second: to nothing, with the picture

def fit(cut, scenes, hit, total):
    """`scenes`: where the scenes of `starts` begin in this cut, `hit` and `total`, all in seconds."""
    import numpy as np
    from scipy.signal import butter, lfilter, sosfiltfilt

    t = TAKES[cut]
    src = os.path.join(CACHE, t['take'] + '.mp3')

    def read(args):
        raw = subprocess.run(['ffmpeg', '-v', 'error', *args, '-ar', str(SR), '-ac', '2', '-f', 'f32le', '-'], check=True, capture_output=True).stdout
        return np.frombuffer(raw, np.float32).reshape(-1, 2).astype(np.float64)

    take = read(['-i', src])
    at = lambda s: int(round(s * SR))
    out = np.zeros((at(total), 2))
    marks = list(zip([0.0, *t['starts'], t['hit']], [0.0, *scenes, hit]))
    XF = 0.06  # the joins: each part runs on this long under the next one's fade in
    for (a, fa), (b, fb) in zip(marks, marks[1:]):
        tempo = (b - a) / (fb - fa)
        if not 0.9 < tempo < 1.1:
            print(f'  ! {cut}: {a:.1f}-{b:.1f} s is stretched to {1 / tempo:.3f}: listen to it, or have the score made again')
        cut_out = f'atrim=start={a}:duration={b - a + 1},asetpts=PTS-STARTPTS'
        part = read(['-i', src, '-af', cut_out if abs(tempo - 1) < 2e-3 else f'{cut_out},rubberband=tempo={tempo:.6f}:channels=together'])
        n = at(fb) - at(fa) + at(XF)
        part = part[:n]
        g = np.ones(len(part))
        if fa > 0: g[:at(XF)] = np.sin(np.linspace(0, np.pi / 2, at(XF))) ** 2
        g[-at(XF):] *= np.cos(np.linspace(0, np.pi / 2, at(XF))) ** 2
        i = at(fa)
        part, g = part[:len(out) - i], g[:len(out) - i]
        out[i:i + len(part)] += part * g[:, None]
        print(f'  {cut}: take {a:7.2f}-{b:7.2f} s -> {fa:7.2f}-{fb:7.2f} s  (x{1 / tempo:.3f})')

    # K-weighting (BS.1770), so that levels are set as they are heard
    def loud(x, window=0.4):
        y = lfilter([1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585], x, axis=0)
        y = lfilter([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621], y, axis=0)
        p = np.cumsum(np.vstack([np.zeros(2), y ** 2]), axis=0).sum(1)
        half = at(window / 2)
        i = np.arange(len(x))
        lo, hi = np.maximum(0, i - half), np.minimum(len(x), i + half)
        return -0.691 + 10 * np.log10((p[hi] - p[lo]) / (hi - lo) + 1e-12)

    # The take grows louder by some 8 dB as it goes, until it is over the
    # voices. It is ridden to a level that hardly rises: over 8 s at a time, so
    # that its own swells are kept, and never by more than 9 dB.
    if 'level' in t:
        end = at(hit)
        step = at(0.05)
        now = loud(out[:end], 8.0)[::step]
        aim = np.linspace(*t['level'], len(now))
        ride = np.clip(aim - now, -9, 6)
        k = 40  # 2 s either side
        c = np.cumsum(np.concatenate([[0], np.full(k, ride[0]), ride, np.full(k, ride[-1])]))
        ride = (c[2 * k:] - c[:-2 * k])[:len(ride)] / (2 * k)
        out[:end] *= (10 ** (np.interp(np.arange(end), np.arange(len(ride)) * step, ride) / 20))[:, None]
        print(f'  ridden by {ride.min():+.1f} to {ride.max():+.1f} dB')

    # The last chord: the take's own, and its ring held on by a freeze of it.
    left = total - hit
    N = at(left)
    dry = take[at(t['hit']):at(t['hit']) + N]
    dry = np.pad(dry, ((0, N - len(dry)), (0, 0)))
    dry[:at(XF)] *= (np.sin(np.linspace(0, np.pi / 2, at(XF))) ** 2)[:, None]

    dry *= (10 ** (t['lift'] * np.clip((np.arange(N) / SR - 0.5) / 0.9, 0, 1) / 20))[:, None]

    # The ring held on: the notes of the take's own chord, each as loud as it is
    # there and in the take's own tuning, two tones a hair apart left and
    # right, the high ones dying first, as a struck string's do.
    ring = take[at(t['ring'][0]):at(t['ring'][1])].mean(1)
    size = 65536
    spec = np.mean([np.abs(np.fft.rfft(ring[p:p + size] * np.hanning(size))) for p in range(0, len(ring) - size + 1, size // 4)], axis=0)
    hz = np.fft.rfftfreq(size, 1 / SR)
    notes = []
    for n in range(28, 89):
        if n % 12 not in t['chord']: continue
        f0 = 440 * 2 ** ((n - 69) / 12)
        near = np.flatnonzero((hz > f0 * 2 ** (-35 / 1200)) & (hz < f0 * 2 ** (35 / 1200)))
        if len(near) == 0: near = np.array([int(round(f0 / hz[1]))])
        i = near[spec[near].argmax()]
        l, c, r = np.log(spec[i - 1:i + 2] + 1e-12)
        notes.append((f0, spec[i], 1200 * np.log2((i + 0.5 * (l - r) / (l - 2 * c + r)) * hz[1] / f0)))
    top = max(a for _, a, _ in notes)
    tune = np.average([d for _, _, d in notes], weights=[a if a > top * 0.1 else 0 for _, a, _ in notes])
    peaks = [(f0 * 2 ** (tune / 1200), a / top) for f0, a, _ in notes if a > top * 10 ** (-48 / 20)]
    # and its root, for the body a last chord has
    peaks += [(t['root'] * 2 ** (tune / 1200), 0.6), (t['root'] * 2 ** (1 + tune / 1200), 0.4)]
    rng = np.random.default_rng(7)
    s = np.arange(N) / SR
    pad = np.zeros((N, 2))
    for f0, a in peaks:
        # a chord is not one loud note: the partials are brought nearer to each other
        a = a ** 0.7 * np.exp(-s * 0.10 * (f0 / 200) ** 0.9)
        for side in (0, 1):
            slow = 1 + 0.10 * np.sin(2 * np.pi * rng.uniform(0.11, 0.27) * s + rng.uniform(0, 6.28))
            pad[:, side] += a * slow * np.sin(2 * np.pi * (f0 + (side - 0.5) * rng.uniform(0.10, 0.24)) * s + rng.uniform(0, 6.28))
    print('  the ring:', ' '.join(f'{p[0]:.0f}' for p in sorted(peaks)), f'Hz, {tune:+.0f} cents')

    want = np.interp(s, [0, left - GONE, left], [t['lands'], LAST_LUFS, LAST_LUFS - 3])
    # The chord blooms as the note is struck: up over most of a second.
    bloom = np.sin(np.clip(s / 0.9, 0, 1) * np.pi / 2) ** 2
    pad *= (10 ** ((want - loud(pad)) / 20) * bloom)[:, None]
    # The take's own ring stays where it is louder than that, and is brought
    # down to it: slowly, so that nothing is heard to move.
    tail = dry + pad
    for _ in range(3):
        g = np.minimum(0, want - loud(tail)) if _ == 0 else want - loud(tail)
        k = at(0.5)
        c = np.cumsum(np.concatenate([np.full(k, g[0]), g, np.full(k, g[-1])]))
        g = (c[2 * k:] - c[:-2 * k])[:N] / (2 * k)
        g *= np.clip(s / 0.6, 0, 1)  # the strike itself is as it was played
        tail *= (10 ** (g / 20))[:, None]
    # The last bars before it are ridden a little towards each other, so that
    # the chord is the largest thing at the end and nothing before it jumps.
    a0, a1 = at(hit - 7.5), at(hit)
    seg = loud(out[a0:a1])
    k = at(1.5)
    c = np.cumsum(np.concatenate([np.full(k, seg[0]), seg, np.full(k, seg[-1])]))
    mean = (c[2 * k:] - c[:-2 * k])[:a1 - a0] / (2 * k)
    fade = np.clip(np.minimum(np.arange(a1 - a0), a1 - a0 - np.arange(a1 - a0)) / at(1.0), 0, 1)
    out[a0:a1] *= (10 ** (np.clip(mean - seg, -4, 4) * 0.45 * fade / 20))[:, None]
    tail[-at(GONE):] *= (np.cos(np.linspace(0, np.pi / 2, at(GONE))) ** 2)[:, None]
    out[at(hit):] += tail[:len(out) - at(hit)]

    peak = np.abs(out).max()
    if peak > 0.98: out *= 0.98 / peak
    pcm = (np.clip(out, -1, 1) * 32767).round().astype('<i2').tobytes()
    dest = os.path.join(OUT, f'{cut}.wav')
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 's16le', '-ar', str(SR), '-ac', '2', '-i', '-', '-c:a', 'pcm_s16le', dest], input=pcm, check=True)
    print(f'  {os.path.normpath(dest)}: {total:.2f} s, the last chord at {hit:.2f} s, peak {peak:.2f}')

def main():
    if sys.argv[1] == 'fit':
        for cut, spec in json.load(sys.stdin).items(): fit(cut, **spec)
        return
    cut = sys.argv[1]
    n = int(sys.argv[2]) if len(sys.argv) > 2 else 2
    plan = {'positive_global_styles': GLOBAL_POS, 'negative_global_styles': GLOBAL_NEG, 'sections': PLANS[cut]}
    total = sum(s['duration_ms'] for s in PLANS[cut])
    print(cut, 'total', total / 1000, 's')
    os.makedirs(CACHE, exist_ok=True)
    for v in range(n):
        mp3 = os.path.join(CACHE, f'{cut}-{VERSION[cut]}-v{v}.mp3')
        if not os.path.exists(mp3):
            audio = post('/v1/music?output_format=mp3_44100_192',
                         {'composition_plan': plan, 'model_id': 'music_v1', 'respect_sections_durations': True}, raw=True)
            open(mp3, 'wb').write(audio)
        d = subprocess.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', mp3],
                           capture_output=True, text=True).stdout.strip()
        print(' ', mp3, d, 's')

if __name__ == '__main__':
    main()
