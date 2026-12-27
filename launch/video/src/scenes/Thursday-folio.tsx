import React from 'react'

// Folio: an invented drawing program, filling Sam's screen (1440x900) with
// chapter four in progress: the harbour at dawn and the lighthouse. Drawn by the
// film, so no maker's program is on it. The canvas is dark and quiet; the
// picture is painted except for one corner, still in pencil.

const SANS = 'Inter, system-ui, sans-serif'
const INK = '#8d8f9c'

/** A small repeatable scatter, the same on every frame. */
const rnd = (i: number) => {
  const v = Math.sin(i * 127.1 + 311.7) * 43758.5453
  return v - Math.floor(v)
}
const range = (n: number) => Array.from({ length: n }, (_, i) => i)

// The picture's edges on the screen.
const ART = { x: 84, y: 70, w: 1096, h: 796 }
const SEA = 540

const Sky: React.FC = () => (
  <g>
    <rect x={ART.x} y={ART.y} width={ART.w} height={SEA - ART.y} fill="url(#sky)" />
    {range(46).map((i) => (
      <circle key={i} cx={ART.x + rnd(i) * ART.w} cy={ART.y + rnd(i + 90) * 170} r={0.6 + rnd(i + 7) * 1.1} fill="#fff6e4" opacity={0.15 + rnd(i + 3) * 0.45} />
    ))}
    <circle cx={430} cy={SEA} r={230} fill="url(#sunglow)" />
    <circle cx={430} cy={SEA - 8} r={46} fill="#fff0c4" />
    <g filter="url(#soft)">
      {(
        [
          [300, 250, 190, 15, '#514a7c', 0.85], [390, 266, 150, 10, '#d98a86', 0.7],
          [760, 190, 230, 18, '#453f70', 0.8], [830, 208, 170, 9, '#c9808a', 0.65],
          [190, 390, 170, 13, '#8a6489', 0.9], [240, 404, 120, 7, '#f6b98c', 0.95],
          [660, 420, 240, 14, '#9a6c8c', 0.85], [700, 436, 190, 7, '#ffc996', 0.95],
          [980, 350, 220, 16, '#6d5684', 0.8], [960, 368, 150, 7, '#eea089', 0.8],
          [520, 478, 200, 6, '#ffdca8', 0.85],
        ] as Array<[number, number, number, number, string, number]>
      ).map(([cx, cy, rx, ry, fill, o], i) => (
        <ellipse key={i} cx={cx} cy={cy} rx={rx} ry={ry} fill={fill} opacity={o} />
      ))}
    </g>
    {(
      [[560, 250, 15], [604, 232, 11], [636, 262, 9], [330, 320, 8]] as Array<[number, number, number]>
    ).map(([x, y, s], i) => (
      <path key={i} d={`M${x - s} ${y} q${s * 0.55} ${-s * 0.6} ${s} 0 q${s * 0.45} ${-s * 0.6} ${s} 0`} fill="none" stroke="#2c2747" strokeWidth={2.2} strokeLinecap="round" />
    ))}
  </g>
)

/** The far shore, with the town still half asleep. */
const Shore: React.FC = () => (
  <g>
    <path d={`M${ART.x} ${SEA} V502 C150 488 190 470 250 480 C300 488 320 512 380 522 C420 530 470 ${SEA} 520 ${SEA} Z`} fill="#6b5178" />
    <path d={`M${ART.x} ${SEA} V522 C140 508 200 512 260 524 C300 532 330 ${SEA} 370 ${SEA} Z`} fill="#4b3a63" />
    {range(15).map((i) => {
      const x = 96 + i * 17 + rnd(i) * 6
      const h = 11 + rnd(i + 4) * 14
      const y = SEA - 6 - h - rnd(i + 8) * 6
      return (
        <g key={i}>
          <rect x={x} y={y} width={13} height={h + 6} fill={i % 3 ? '#3c3058' : '#584068'} />
          <path d={`M${x - 2} ${y} l8.5 -8 l8.5 8 Z`} fill="#7c4658" />
          {i % 3 === 0 && <rect x={x + 4} y={y + 5} width={4} height={5} fill="#ffd58a" />}
        </g>
      )
    })}
    <path d={`M600 ${SEA} C680 524 740 528 800 ${SEA} Z`} fill="#8a6283" opacity={0.75} />
  </g>
)

const Water: React.FC = () => (
  <g>
    <rect x={ART.x} y={SEA} width={ART.w} height={ART.y + ART.h - SEA} fill="url(#sea)" />
    {/* the sun's road */}
    {range(70).map((i) => {
      const t = i / 70
      const y = SEA + 4 + t * 250
      const spread = 30 + t * 120
      const w = 12 + rnd(i) * 46 * (1 - t * 0.4)
      return <rect key={i} x={430 - w / 2 + (rnd(i + 20) - 0.5) * spread} y={y} width={w} height={2.4 + t * 2} rx={2} fill={t < 0.45 ? '#ffe2a6' : '#f5a979'} opacity={0.85 - t * 0.55} />
    })}
    {range(150).map((i) => {
      const t = rnd(i + 200)
      const y = SEA + 6 + t * t * 310
      const x = ART.x + 10 + rnd(i + 400) * (ART.w - 90)
      const w = 14 + rnd(i + 600) * 52 * (0.4 + t)
      return <path key={i} d={`M${x} ${y} q${w / 2} ${-2 - t * 3} ${w} 0`} fill="none" stroke={rnd(i + 800) > 0.62 ? '#e9a487' : '#232a52'} strokeWidth={1.4 + t * 1.8} opacity={0.55} strokeLinecap="round" />
    })}
    <path d="M1000 560 q10 70 -8 150 q22 -60 44 -150 Z" fill="#ffd9a0" opacity={0.2} filter="url(#soft)" />
  </g>
)

const Lighthouse: React.FC = () => (
  <g>
    {/* the beam, out to sea */}
    <path d="M1016 213 L520 120 L520 250 Z" fill="url(#beam)" />
    <path d="M1036 213 L1180 184 L1180 244 Z" fill="#ffe2a0" opacity={0.2} />
    <circle cx={1026} cy={213} r={78} fill="url(#lamp)" />
    {/* the headland */}
    <path d="M846 640 C872 600 884 566 918 548 C938 520 956 498 990 490 C1030 474 1070 480 1100 498 C1130 500 1150 470 1180 462 V712 C1100 700 1050 690 990 678 C930 668 880 662 846 640 Z" fill="#2f2949" />
    <path d="M918 548 L956 560 L990 490 L1004 540 L1060 528 L1100 498 L1118 560 L1180 540 V610 L1100 598 L1050 640 L990 604 L930 628 L884 600 Z" fill="#433861" />
    <path d="M990 490 L1004 540 L956 560 Z M1100 498 L1118 560 L1060 528 Z M930 628 L990 604 L972 660 Z" fill="#7a5570" opacity={0.8} />
    <path d="M938 522 C970 494 1060 470 1100 498 C1070 506 1000 508 938 522 Z" fill="#54604f" />
    {/* the tower: lit from the sunrise, on its left */}
    <path d="M990 492 L1005 244 H1047 L1062 492 Z" fill="#f6e7d6" />
    <path d="M1030 244 H1047 L1062 492 H1036 Z" fill="#b59bb0" />
    <path d="M1000.6 317 L1002.9 279 H1045 L1047.2 317 Z M994.6 416 L997 376 H1053.3 L1055.8 416 Z" fill="#b9484f" />
    <path d="M1033 279 H1045 L1047.2 317 H1034.6 Z M1037.5 376 H1053.3 L1055.8 416 H1040 Z" fill="#82324a" />
    {[344, 446].map((y) => (
      <path key={y} d={`M1018 ${y} q6 -8 12 0 v14 h-12 Z`} fill="#3b3054" />
    ))}
    <rect x={996} y={236} width={60} height={10} rx={2} fill="#2b2342" />
    {range(9).map((i) => (
      <rect key={i} x={999 + i * 6.7} y={222} width={1.8} height={15} fill="#2b2342" />
    ))}
    <rect x={998} y={220} width={56} height={3} fill="#2b2342" />
    <rect x={1008} y={196} width={36} height={40} fill="#ffdf93" />
    <circle cx={1026} cy={213} r={11} fill="#fffbe8" />
    <path d="M1008 196 v40 M1020 196 v40 M1032 196 v40 M1044 196 v40" stroke="#4a3550" strokeWidth={2} />
    <path d="M1003 197 C1006 174 1016 168 1026 167 C1036 168 1046 174 1049 197 Z" fill="#a23f4b" />
    <path d="M1026 167 v-13" stroke="#2b2342" strokeWidth={2.5} />
    <circle cx={1026} cy={152} r={3.5} fill="#2b2342" />
    {/* the keeper's cottage */}
    <rect x={1064} y={456} width={66} height={42} fill="#d9c3b8" />
    <path d="M1058 458 L1097 428 L1136 458 Z" fill="#823a4a" />
    <rect x={1074} y={468} width={14} height={14} fill="#ffd27a" />
    <rect x={1102} y={470} width={14} height={28} fill="#4b3450" />
    {range(26).map((i) => (
      <ellipse key={i} cx={862 + rnd(i + 30) * 310} cy={662 + rnd(i + 60) * 34} rx={8 + rnd(i) * 18} ry={2} fill="#f0b193" opacity={0.28} />
    ))}
  </g>
)

const Boat: React.FC<{ x: number; y: number; s: number; hull: string; mast?: number }> = ({ x, y, s, hull, mast = 120 }) => (
  <g transform={`translate(${x} ${y}) scale(${s})`}>
    <g opacity={0.35}>
      <path d="M-66 24 C-40 46 40 46 72 22 C40 34 -40 36 -66 24 Z" fill="#141a3a" />
      <path d={`M0 30 q5 16 -3 30 q7 14 0 28`} fill="none" stroke="#141a3a" strokeWidth={3} />
    </g>
    <path d={`M0 0 V${-mast}`} stroke="#2a2140" strokeWidth={4} />
    <path d={`M0 ${-mast} L62 -6 M0 ${-mast} L-58 -4`} stroke="#2a2140" strokeWidth={1} opacity={0.8} />
    <path d={`M2 ${-mast + 14} C16 ${-mast + 44} 12 ${-mast + 70} 8 ${-mast + 92} L2 ${-mast + 90} Z`} fill="#e9d5c2" />
    <path d={`M0 ${-mast} l20 6 l-20 6 Z`} fill="#c6555a" />
    <path d="M-68 -4 C-58 30 54 34 76 -10 C40 4 -30 6 -68 -4 Z" fill={hull} />
    <path d="M-66 0 C-30 10 40 8 73 -6" fill="none" stroke="#f3d9bd" strokeWidth={3} />
    <rect x={-34} y={-20} width={30} height={20} rx={3} fill="#cfb7ae" />
    <rect x={-28} y={-16} width={9} height={8} fill="#ffd58a" />
  </g>
)

/** The quay, and on it the keeper's daughter with her lantern. */
const Quay: React.FC = () => (
  <g>
    <path d={`M${ART.x} 716 L392 702 L418 724 L420 790 L${ART.x} 826 Z`} fill="#3a3050" />
    <path d={`M${ART.x} 716 L392 702 L418 724 L${ART.x} 746 Z`} fill="#8b6677" />
    {range(30).map((i) => {
      const x = ART.x + (i % 10) * 33 + (Math.floor(i / 10) % 2) * 14
      const y = 748 + Math.floor(i / 10) * 21 - (i % 10) * 2.6
      return <path key={i} d={`M${x} ${y} h28 v17 h-28 Z`} fill="none" stroke="#211b35" strokeWidth={2} opacity={0.6} />
    })}
    {[150, 262].map((x) => (
      <g key={x}>
        <rect x={x} y={694} width={14} height={30} rx={3} fill="#2a2140" />
        <ellipse cx={x + 7} cy={694} rx={10} ry={4} fill="#4b3a5c" />
      </g>
    ))}
    <circle cx={378} cy={678} r={56} fill="url(#lamp)" />
    <g>
      <path d="M346 718 l4 -18 M360 718 l-2 -18" stroke="#2a2140" strokeWidth={6} strokeLinecap="round" />
      <path d="M340 702 C342 674 346 660 354 658 C362 660 370 676 372 702 Z" fill="#d99441" />
      <path d="M354 658 C362 660 370 676 372 702 L358 702 Z" fill="#a9652f" />
      <circle cx={354} cy={647} r={11} fill="#e8b595" />
      <path d="M342 648 C340 630 368 630 366 646 C362 640 352 640 348 646 C346 652 346 660 340 664 C340 658 342 654 342 648 Z" fill="#33202e" />
      <path d="M364 668 L378 670" stroke="#d99441" strokeWidth={6} strokeLinecap="round" />
      <path d="M378 670 v6" stroke="#2a2140" strokeWidth={1.5} />
      <rect x={372} y={676} width={12} height={15} rx={3} fill="#ffe9ae" stroke="#2a2140" strokeWidth={1.8} />
    </g>
  </g>
)

/** What is not painted yet: the rowing boat and the rocks, in pencil. */
const Pencil: React.FC = () => (
  <g>
    <path d="M760 866 C770 830 800 828 812 800 C850 790 866 758 906 762 C936 736 990 752 1016 730 C1056 738 1090 714 1120 724 C1140 708 1164 712 1180 704 V866 Z" fill="#efe6d6" />
    <g fill="none" stroke="#4b4452" strokeLinecap="round" strokeWidth={1.6} opacity={0.8}>
      <path d="M852 816 C880 858 990 860 1028 808 C970 826 902 830 852 816 Z M856 820 C900 838 980 836 1024 812" />
      <path d="M854 813 C884 796 990 790 1028 806 M900 818 l-6 22 M950 820 l2 24 M888 806 l90 -4" />
      <path d="M936 806 L1046 764 M944 810 L1054 770 M1046 764 q20 -10 24 0 q-4 10 -16 6" />
      <path d="M1066 852 C1070 812 1104 792 1130 804 C1150 778 1176 786 1180 800 M1090 842 l22 -28 M1102 848 l26 -34 M1118 850 l24 -30" />
      <path d="M792 852 c14 -18 40 -20 52 -2 M800 858 h60" />
    </g>
    <g stroke="#4b4452" strokeWidth={0.8} opacity={0.4}>
      {range(14).map((i) => (
        <path key={i} d={`M${878 + i * 9} 838 l12 -14`} />
      ))}
    </g>
  </g>
)

const Picture: React.FC = () => (
  <g clipPath="url(#art)">
    <Sky />
    <Shore />
    <Water />
    <Lighthouse />
    <Boat x={640} y={626} s={0.62} hull="#3b5b73" mast={150} />
    <Boat x={250} y={668} s={0.95} hull="#a2484f" mast={160} />
    <Boat x={556} y={742} s={1.25} hull="#2f4a66" mast={170} />
    <Quay />
    <Pencil />
    <rect x={ART.x} y={ART.y} width={ART.w} height={ART.h} filter="url(#grain)" />
    {/* the brush, resting where Sam left off */}
    <circle cx={870} cy={782} r={17} fill="none" stroke="#fff" strokeWidth={1.4} opacity={0.85} />
  </g>
)

const TOOLS = [
  // brush, pencil, eraser, fill, picker, select, hand, zoom
  'M5 19c3 0 4-1 4-3a3 3 0 0 1 3-3M11 12l8-9 2 2-8 9z',
  'M4 20l1-5L16 4l4 4L9 19z M14 6l4 4',
  'M8 19l-5-5 10-10 7 7-8 8z M8 9l7 7 M12 19h9',
  'M5 11l7-7 7 7-7 7z M5 11h14 M20 15c2 3 1 5 0 5s-2-2 0-5z',
  'M14 6l4 4 M16 8l-9 9-3 3 1-4 9-9 M13 4l7 7',
  'M5 5h3M11 5h3M17 5h2v3M19 11v3M19 17v2h-3M13 19h-3M7 19H5v-2M5 14v-3M5 8V5',
  'M7 13V6a1.5 1.5 0 0 1 3 0v5V4.5a1.5 1.5 0 0 1 3 0V11V6a1.5 1.5 0 0 1 3 0v6V9a1.5 1.5 0 0 1 3 0v6c0 4-3 6-6 6s-5-2-8-7c0-2 2-2 5 1',
  'M10 4a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M15 15l5 5',
]

const LAYERS: Array<[string, string]> = [
  ['Linework', '#efe6d6'],
  ['Lantern light', '#ffd58a'],
  ['Lighthouse', '#f6e7d6'],
  ['Boats', '#a2484f'],
  ['Harbour wall', '#8b6677'],
  ['Water', '#4a4f80'],
  ['Dawn sky', '#f0a878'],
  ['Paper', '#d8cfbf'],
]

export const Folio: React.FC = () => (
  <svg width={1440} height={900} viewBox="0 0 1440 900" style={{ display: 'block', fontFamily: SANS }}>
    <defs>
      <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stopColor="#1f2650" />
        <stop offset="0.45" stopColor="#4d477a" />
        <stop offset="0.7" stopColor="#a8688a" />
        <stop offset="0.87" stopColor="#f0a07c" />
        <stop offset="1" stopColor="#ffd89c" />
      </linearGradient>
      <linearGradient id="sea" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0" stopColor="#d9948a" />
        <stop offset="0.16" stopColor="#77608a" />
        <stop offset="0.55" stopColor="#384270" />
        <stop offset="1" stopColor="#1c2447" />
      </linearGradient>
      <radialGradient id="sunglow">
        <stop offset="0" stopColor="#ffe6a8" stopOpacity="0.95" />
        <stop offset="0.35" stopColor="#ffbd80" stopOpacity="0.45" />
        <stop offset="1" stopColor="#ff9d7a" stopOpacity="0" />
      </radialGradient>
      <radialGradient id="lamp">
        <stop offset="0" stopColor="#ffe9ae" stopOpacity="0.8" />
        <stop offset="0.4" stopColor="#ffc877" stopOpacity="0.25" />
        <stop offset="1" stopColor="#ffc877" stopOpacity="0" />
      </radialGradient>
      <linearGradient id="beam" x1="1" y1="0" x2="0" y2="0">
        <stop offset="0" stopColor="#ffe6a8" stopOpacity="0.55" />
        <stop offset="1" stopColor="#ffe6a8" stopOpacity="0" />
      </linearGradient>
      <filter id="soft" x="-20%" y="-200%" width="140%" height="500%">
        <feGaussianBlur stdDeviation="4" />
      </filter>
      <filter id="grain" x="0" y="0" width="100%" height="100%">
        <feTurbulence type="fractalNoise" baseFrequency="0.8" numOctaves="2" seed="7" />
        <feColorMatrix type="matrix" values="0 0 0 0 0.9  0 0 0 0 0.85  0 0 0 0 0.75  0.22 0 0 0 -0.05" />
      </filter>
      <clipPath id="art">
        <rect x={ART.x} y={ART.y} width={ART.w} height={ART.h} />
      </clipPath>
    </defs>

    <rect width={1440} height={900} fill="#131419" />
    <rect x={ART.x} y={ART.y + 8} width={ART.w} height={ART.h} fill="#000" opacity={0.45} filter="url(#soft)" />
    <Picture />

    {/* the title strip */}
    <rect width={1440} height={40} fill="#1c1d24" />
    <path d="M18 12h11l5 5v11H18z" fill="#c9a0e8" opacity={0.85} />
    <text x={44} y={25} fontSize={13.5} fontWeight={650} fill="#e8e6f0">Folio</text>
    <text x={96} y={25} fontSize={13} fill={INK}>File   Edit   View   Layer</text>
    <text x={632} y={25} fontSize={13} fill="#cfcdd8" textAnchor="middle">Chapter four: the harbour at dawn</text>
    <text x={1420} y={25} fontSize={12.5} fill={INK} textAnchor="end">64%</text>

    {/* the tools */}
    <rect y={40} width={52} height={860} fill="#1a1b22" />
    <rect x={9} y={55} width={34} height={34} rx={8} fill="#383a49" />
    {TOOLS.map((d, i) => (
      <path key={i} d={d} transform={`translate(14 ${60 + i * 44})`} fill="none" stroke={i ? INK : '#f1eefa'} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round" />
    ))}
    <rect x={20} y={432} width={20} height={20} rx={4} fill="#3b5b73" stroke="#5a5c6b" />
    <rect x={11} y={420} width={20} height={20} rx={4} fill="#f0a878" stroke="#1a1b22" strokeWidth={2} />

    {/* the layers */}
    <rect x={1208} y={40} width={232} height={860} fill="#1a1b22" />
    <text x={1226} y={70} fontSize={12.5} fontWeight={650} fill="#dddbe6">Layers</text>
    <path d="M1416 60v12M1410 66h12" stroke={INK} strokeWidth={1.6} />
    {LAYERS.map(([name, tint], i) => {
      const y = 84 + i * 48
      return (
        <g key={name}>
          {i === 0 && <rect x={1216} y={y} width={216} height={44} rx={8} fill="#31333f" />}
          <rect x={1226} y={y + 7} width={42} height={30} rx={4} fill="#2a2c37" />
          {i === 0 ? (
            <path d={`M1232 ${y + 28} q10 -16 18 -6 t14 -8`} fill="none" stroke={tint} strokeWidth={1.3} />
          ) : (
            <path d={`M1228 ${y + 35} v-${10 + rnd(i) * 10} q10 -8 20 0 t18 -2 v${12 + rnd(i) * 8} z`} fill={tint} />
          )}
          <text x={1280} y={y + 27} fontSize={12.5} fill={i === 0 ? '#f1eefa' : '#b6b5c2'}>{name}</text>
          <path d={`M1398 ${y + 22} q9 -9 18 0 q-9 9 -18 0 z`} fill="none" stroke={INK} strokeWidth={1.3} />
          <circle cx={1407} cy={y + 22} r={2.6} fill={INK} />
        </g>
      )
    })}
    {(['Brush size', 'Opacity'] as const).map((name, i) => (
      <g key={name}>
        <text x={1226} y={812 + i * 42} fontSize={11.5} fill={INK}>{name}</text>
        <rect x={1226} y={821 + i * 42} width={196} height={3} rx={2} fill="#383a49" />
        <circle cx={i ? 1372 : 1284} cy={822.5 + i * 42} r={6} fill="#dddbe6" />
      </g>
    ))}
  </svg>
)
