// Where a limit stands against a steady pace: shared by the chat's quota line and the usage screen.
// Plain functions with relative imports only, so tests run them without a window.
import type { UsageWindow } from '../../../shared/models.ts'

export type QuotaLevel = 'ok' | 'warn' | 'over'

export interface WeekPace {
  /** Day of the week, 1 to 7. */
  day: number
  /** The share a steady pace allows by now (day × 100/7). */
  pace: number
}

const DAY = 86_400_000

/** The week's plain window ("Weekly"). */
export const isPlainWeek = (w: UsageWindow) => /^weekly$/i.test(w.label.trim())

/** The week's own window: "Weekly", or one named for its model that ends on the week ("Gemini 7d", "Argon Weekly"). */
export const isWeek = (w: UsageWindow) => /^(weekly|.* (7d|weekly))$/i.test(w.label.trim())

/** The day and steady-pace share of a week's window; none for other windows or while its reset is unknown. */
export function weekPace(w: UsageWindow, now = Date.now()): WeekPace | null {
  const resetsAt = w.resetsAt ?? null
  if (!isWeek(w) || !resetsAt) return null
  const day = Math.min(7, Math.max(1, Math.floor((now - (resetsAt - 7 * DAY)) / DAY) + 1))
  return { day, pace: Math.round(((day * 100) / 7) * 10) / 10 }
}

/** White (ok), amber (warn) or red (over): against the pace when the window has one, else against fixed shares. */
export function quotaLevel(percent: number, pace: number | null): QuotaLevel {
  if (pace !== null) return percent >= 100 || percent > pace ? 'over' : percent >= pace * 0.75 ? 'warn' : 'ok'
  return percent >= 90 ? 'over' : percent >= 70 ? 'warn' : 'ok'
}

/** Whole days ("1d", "6d") once `hours` reach a day, else null: a longer wait reads in days, never in hours. */
export function wholeDays(hours: number): string | null {
  return hours >= 24 ? `${Math.floor(hours / 24)}d` : null
}
