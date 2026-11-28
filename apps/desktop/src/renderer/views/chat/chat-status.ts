// What the chat shows above its box besides the message: the checklist the agent is working through
// (its `plan` entries) and the plan limits of the login the bot runs on (5-hour session, week).
// Plain functions, so they can be tested without a window.
import { stepLogin } from '../../../shared/fallbacks.ts'
import type { Bot, Entry, PlanItem, Usage, UsageWindow } from '../../../shared/models.ts'
import { isPlainWeek, quotaLevel, weekPace, wholeDays, type QuotaLevel } from '../usage/quota-pace.ts'

export interface PlanView {
  items: PlanItem[]
  done: number
}

/**
 * The checklist of the chat's latest turn: the bot's last `plan` entry, while the bot works or something on it
 * is still open. None for an older turn's plan (the next turn didn't write one) unless `keep` ("Update plan" is
 * on) and something on it is open, nor for a finished plan once the bot is idle, nor a plan with nothing in it.
 * The full conversation keeps every plan.
 */
export function currentPlan(entries: Entry[], working: boolean, keep = false): PlanView | null {
  let plan: Entry | null = null
  let turn = 0
  for (const e of entries) {
    if (e.turn > turn) turn = e.turn
    if (e.kind === 'plan' && (!plan || e.seq > plan.seq)) plan = e
  }
  const items = plan?.data.entries ?? []
  if (!plan || !items.length) return null
  const done = items.filter((i) => i.status === 'completed').length
  const open = done < items.length
  const latest = plan.turn === turn
  if (!latest && !(keep && open)) return null
  if (!open && !working) return null
  return { items, done }
}

export type { QuotaLevel }

export interface QuotaRow {
  id: string
  /** The provider's id ("claude", "antigravity"): its color tells the rows of different agents apart. */
  provider: string
  /** "Session", "Week", or the window's own name ("Opus"). */
  title: string
  percent: number
  /** Time left before it resets: "2h55", "45m", "3d". */
  reset: string | null
  /** The week's share the pace allows by now (day × 100/7); only on the week. */
  pace: number | null
  /** Day of the week, 1 to 7; only on the week. */
  day: number | null
  level: QuotaLevel
}

/** "2h55", "45m", "3d" until `at`. */
export function untilShort(at: number, now: number): string {
  const s = Math.max(0, (at - now) / 1000)
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  const days = wholeDays(h)
  if (days) return days
  if (h > 0) return `${h}h${String(m).padStart(2, '0')}`
  return `${m}m`
}

function titleOf(w: UsageWindow): string {
  if (w.label === '5-hour') return 'Session'
  if (isPlainWeek(w)) return 'Week'
  return w.label.split(' · ')[1] ?? w.label
}

/**
 * The plan limits of the login a bot runs on: its agent's reading for the bot's login profile, or the default
 * login's when it has none. The week carries the day and the share a steady pace allows by now. Notes that aren't a
 * share of a cap (today's tokens, a balance) are left out. None while the login has no reading.
 */
export function quotaRows(usage: Usage, backend: string, loginProfile: string | null | undefined, now = Date.now()): QuotaRow[] {
  const provider = usage.providers.find((p) => p.id === backend)
  if (!provider) return []
  const windows = loginProfile ? provider.loginProfiles?.find((l) => l.id === loginProfile)?.windows : provider.windows
  return (windows ?? [])
    .filter((w) => !w.text)
    .map((w): QuotaRow => {
      const resetsAt = w.resetsAt ?? null
      const week = weekPace(w, now)
      return {
        id: w.id,
        provider: provider.id,
        title: titleOf(w),
        percent: w.percent,
        reset: resetsAt ? untilShort(resetsAt, now) : null,
        pace: week?.pace ?? null,
        day: week?.day ?? null,
        level: quotaLevel(w.percent, week?.pace ?? null),
      }
    })
}

/**
 * The limits of the login `bot` answers on right now: its fallback step's agent and login while it runs on one, else its
 * own agent and login profile (see `quotaRows`).
 */
export function botQuotaRows(usage: Usage, bot: Bot, now = Date.now()): QuotaRow[] {
  const { backend, loginProfile } = stepLogin(bot) ?? { backend: bot.backend, loginProfile: bot.loginProfile }
  return quotaRows(usage, backend, loginProfile, now)
}
