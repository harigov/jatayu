import React from 'react'
import { AbsoluteFill } from 'remotion'
import { Backdrop } from './components/Backdrop'
import { Caption, Eyebrow } from './components/Caption'
import { AppIcon, Mark, Wordmark } from './components/Mark'
import { AppScreen, IncomingCall, PhoneFrame } from './components/Phone'
import { loadFonts } from './fonts'

loadFonts()

/** A test card for the design system (not part of the film). */
export const Kit: React.FC = () => (
  <Backdrop>
    <AbsoluteFill style={{ padding: 90, display: 'flex', flexDirection: 'column', gap: 30 }}>
      <Eyebrow text="Sunday" />
      <Caption text="Everything you do, in one place." variant="title" align="left" />
      <Caption text="And one assistant who knows it all." variant="line" align="left" at={20} accent={['assistant']} />
      <div style={{ display: 'flex', gap: 30, alignItems: 'center' }}>
        <Mark size={120} />
        <AppIcon size={120} />
        <Wordmark size={96} />
      </div>
    </AbsoluteFill>
    <div style={{ position: 'absolute', right: 520, top: 100 }}>
      <PhoneFrame scale={0.95}><IncomingCall accept={40} /></PhoneFrame>
    </div>
    <div style={{ position: 'absolute', right: 70, top: 100 }}>
      <PhoneFrame scale={0.95}><AppScreen layers={[{ source: { still: 'shots/friday-phone/card.png' } }]} /></PhoneFrame>
    </div>
  </Backdrop>
)
