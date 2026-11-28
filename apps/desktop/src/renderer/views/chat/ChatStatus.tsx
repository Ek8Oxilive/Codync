import { useEffect, useState, type CSSProperties } from 'react'
import { isGroup, isWorkingIn } from '@shared/models'
import { ProgressBar } from '../../components/Controls'
import { Icon } from '../../components/Icon'
import { HStack } from '../../components/Stack'
import { Text, type Tone } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { useMinuteClock } from '../../lib/use-minute-clock'
import { analytics } from '../../store/analytics'
import { useStore } from '../../store/context'
import { providerHue } from '../usage/usage-model'
import { botQuotaRows, currentPlan, type QuotaLevel, type QuotaRow } from './chat-status'
import './chat-status.css'

/**
 * Above the message box: the checklist the agent is working through (open while it works, one line when
 * folded) and the plan limits of the login the bot runs on, as in a terminal's status line. Both are the host's
 * own readings: the agent's `plan` entries and the usage it reads on this computer, no model call. The limits are those of
 * the login the bot answers on (its fallback's while it runs on one), and their countdowns move every minute.
 */
export function ChatStatus({ botId }: { botId: string }) {
  const store = useStore()
  const bot = store.bots.get(botId) ?? null
  const [folded, setFolded] = useState(false)
  const showable = !!bot && !isGroup(bot)
  const hasQuotas = showable && botQuotaRows(store.usage, bot).length > 0
  const now = useMinuteClock(hasQuotas)
  useEffect(() => {
    if (hasQuotas) analytics.track({ event: 'plan_limits_shown' })
  }, [hasQuotas])
  if (!bot || isGroup(bot)) return null
  const plan = currentPlan(store.allEntries(botId), isWorkingIn(bot, botId), bot.planMode === true)
  const quotas = hasQuotas ? botQuotaRows(store.usage, bot, now) : []
  if (!plan && !quotas.length) return null
  return (
    <div className="chat-status">
      {plan ? <PlanCard plan={plan} folded={folded} toggle={() => setFolded((f) => !f)} /> : null}
      {quotas.length ? <QuotaLine rows={quotas} /> : null}
    </div>
  )
}

function PlanCard({ plan, folded, toggle }: { plan: NonNullable<ReturnType<typeof currentPlan>>; folded: boolean; toggle: () => void }) {
  const tr = useTr()
  const active = plan.items.find((i) => i.status === 'in_progress') ?? plan.items.find((i) => i.status !== 'completed')
  return (
    <div className="chat-plan">
      <button className="chat-plan-head" aria-expanded={!folded} onClick={toggle}>
        <Icon name="checklist" size={12} weight="bold" />
        <span className="chat-plan-title">{tr('Tasks')}</span>
        <span className="chat-plan-count">{plan.done}/{plan.items.length}</span>
        {folded && active ? <span className="chat-plan-active">{active.content}</span> : <span className="chat-plan-spacer" />}
        <Icon name={folded ? 'chevron.down' : 'chevron.up'} size={10} />
      </button>
      {folded ? null : (
        <ul className="chat-plan-list">
          {plan.items.map((item, i) => (
            <li key={i} className={`chat-plan-item ${item.status}`}>
              <Icon
                name={item.status === 'completed' ? 'checkmark.circle.fill' : item.status === 'in_progress' ? 'circle.dotted' : 'circle'}
                size={11}
                color={item.status === 'completed' ? 'var(--accent)' : 'var(--tertiary)'}
              />
              <span className={item.status === 'completed' ? 'chat-plan-done' : undefined}>{item.content}</span>
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

const LEVEL_TONE: Record<QuotaLevel, Tone> = { ok: 'accent', warn: 'attention', over: 'danger' }

function QuotaLine({ rows }: { rows: QuotaRow[] }) {
  const tr = useTr()
  return (
    <HStack className="chat-quota" gap={14} wrap role="group" aria-label={tr('Plan limits')}>
      {rows.slice(0, 3).map((r) => (
        <QuotaItem key={r.id} row={r} />
      ))}
    </HStack>
  )
}

function QuotaItem({ row }: { row: QuotaRow }) {
  const tr = useTr()
  const pct = Math.min(100, Math.max(0, row.percent))
  const detail = [
    `${tr(row.title)} ${Math.round(row.percent * 10) / 10}%`,
    row.reset ? `${tr('resets in')} ${row.reset}` : null,
    row.day !== null ? `${tr('day')} ${row.day}/7 · ${row.pace}%` : null,
  ]
    .filter(Boolean)
    .join(' · ')
  const hue = providerHue(row.provider)
  return (
    <HStack
      className={`chat-quota-item ${row.level}${hue ? ' hued' : ''}`}
      gap={6}
      title={detail}
      style={hue ? ({ '--usage-hue': hue } as CSSProperties) : undefined}
    >
      <Text size="callout" tone={hue ? undefined : 'tertiary'} className="chat-quota-title">
        {tr(row.title)}
      </Text>
      <Text size="callout" weight="semibold" tone={LEVEL_TONE[row.level]} tabular className="chat-quota-value">
        {Math.round(row.percent)}%
      </Text>
      <span className="chat-quota-bar" aria-hidden="true">
        <ProgressBar value={pct / 100} label={tr(row.title)} className="chat-quota-track" />
        {row.pace !== null ? <span className="chat-quota-pace" style={{ left: `${row.pace}%` }} /> : null}
      </span>
      {row.reset ? (
        <Text size="callout" tone="tertiary" tabular className="chat-quota-reset">
          ↻ {row.reset}
        </Text>
      ) : null}
      {row.day !== null ? (
        <Text size="callout" tone="tertiary" tabular className="chat-quota-day">
          {row.day}/7
        </Text>
      ) : null}
    </HStack>
  )
}
