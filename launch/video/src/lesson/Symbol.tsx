import React from 'react'
import type { Timeline } from './types'

/** The app's own filled icon (`ui/src/components/ui/Symbol.svelte`), drawn
 *  from the same layers. */
export const AppSymbol: React.FC<{ art: Timeline['symbol']; size: number; color: string }> = ({ art, size, color }) => {
  const id = React.useId()
  if (!art) return null
  const css = `.jl-${id.replace(/\W/g, '')} .s{fill:none;stroke:currentColor;stroke-width:2.3;stroke-linecap:round;stroke-linejoin:round}`
  const html = (h: string) => ({ __html: h.replace('{day}', '7') })
  const cls = `jl-${id.replace(/\W/g, '')}`
  return (
    <svg className={cls} width={size} height={size} viewBox="0 0 24 24" style={{ color, fill: 'currentColor', display: 'block', flex: 'none' }}>
      <style>{css}</style>
      {art.cut && (
        <mask id={`${cls}-cut`}>
          <rect width="24" height="24" fill="#fff" />
          <g fill="#000" stroke="#000" style={{ color: '#000' }} dangerouslySetInnerHTML={html(art.cut)} />
        </mask>
      )}
      {art.back && <g opacity={0.42} dangerouslySetInnerHTML={html(art.back)} />}
      <g mask={art.cut ? `url(#${cls}-cut)` : undefined} dangerouslySetInnerHTML={html(art.front)} />
      {art.mark && <g dangerouslySetInnerHTML={html(art.mark)} />}
    </svg>
  )
}
