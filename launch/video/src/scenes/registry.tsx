import React from 'react'
import type { SceneId, SceneSpec } from '../timeline'
import { Open } from './Open'
import { Roll } from './Roll'
import { Turn } from './Turn'
import { Sunday } from './Sunday'
import { Monday } from './Monday'
import { Browser } from './Browser'
import { Tablet } from './Tablet'
import { Health } from './Health'
import { Keyboard } from './Keyboard'
import { Thursday } from './Thursday'
import { Friday } from './Friday'
import { Home } from './Home'
import { Close } from './Close'

export type SceneProps = { spec: SceneSpec }
export const SCENES: Record<SceneId, React.FC<SceneProps>> = {
  open: Open,
  roll: Roll,
  turn: Turn,
  sunday: Sunday,
  monday: Monday,
  browser: Browser,
  tablet: Tablet,
  health: Health,
  keyboard: Keyboard,
  thursday: Thursday,
  friday: Friday,
  home: Home,
  close: Close,
}
