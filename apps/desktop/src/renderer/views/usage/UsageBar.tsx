import type { CSSProperties } from 'react'
import { ProgressBar } from '../../components/Controls'
import type { QuotaLevel } from './quota-pace'
import './usage.css'

const LEVEL_FILL: Record<QuotaLevel, string> = { ok: 'var(--accent)', warn: 'var(--warning)', over: 'var(--danger)' }

/**
 * A capsule filled to `percent`: the provider's tint below 70%, then amber, red from 90%. With a `level` the fill is
 * white, amber or red by that level instead, and a `pace` (0 to 100) marks where a steady pace would be by now. A `hue`
 * tints the track in the provider's color, so bars of different providers are told apart.
 */
export function UsageBar({ percent, tint, level, pace, hue }: { percent: number; tint: string; level?: QuotaLevel; pace?: number | null; hue?: string | null }) {
  const fill = level ? LEVEL_FILL[level] : percent >= 90 ? 'var(--danger)' : percent >= 70 ? 'var(--warning)' : tint
  const bar = (
    <ProgressBar
      value={Math.min(1, Math.max(0.02, percent / 100))}
      label={`${Math.round(percent)}% used`}
      fill={fill}
      className="usage-bar"
    />
  )
  if (pace == null && !hue) return bar
  return (
    <span className={`usage-bar-paced${hue ? ' usage-bar-hued' : ''}`} style={hue ? ({ '--usage-hue': hue } as CSSProperties) : undefined}>
      {bar}
      {pace == null ? null : <span className="usage-bar-pace" aria-hidden="true" style={{ left: `${pace}%` }} />}
    </span>
  )
}
