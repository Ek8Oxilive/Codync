import { useState } from 'react'
import { isGroup, isWorkingIn } from '@shared/models'
import { Icon } from '../../components/Icon'
import { useTr } from '../../lib/use-language'
import { useStore } from '../../store/context'
import { currentPlan, quotaRows, type QuotaRow } from './chat-status'
import './chat-status.css'

/**
 * Above the message box: the checklist the agent is working through (open while it works, one line when
 * folded) and the plan limits of the login the bot runs on, as in a terminal's status line. Both are the host's
 * own readings: the agent's `plan` entries and the usage it reads on this computer, no model call.
 */
export function ChatStatus({ botId }: { botId: string }) {
  const store = useStore()
  const bot = store.bots.get(botId) ?? null
  const [folded, setFolded] = useState(false)
  if (!bot || isGroup(bot)) return null
  const plan = currentPlan(store.allEntries(botId), isWorkingIn(bot, botId))
  const quotas = quotaRows(store.usage, bot.backend, bot.loginProfile)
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

function QuotaLine({ rows }: { rows: QuotaRow[] }) {
  const tr = useTr()
  return (
    <div className="chat-quota" role="group" aria-label={tr('Plan limits')}>
      {rows.slice(0, 3).map((r) => (
        <QuotaItem key={r.id} row={r} />
      ))}
    </div>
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
  return (
    <span className={`chat-quota-item ${row.level}`} title={detail}>
      <span className="chat-quota-title">{tr(row.title)}</span>
      <span className="chat-quota-value">{Math.round(row.percent)}%</span>
      <span className="chat-quota-bar" aria-hidden="true">
        <span className="chat-quota-fill" style={{ width: `${pct}%` }} />
        {row.pace !== null ? <span className="chat-quota-pace" style={{ left: `${row.pace}%` }} /> : null}
      </span>
      {row.reset ? <span className="chat-quota-reset">↻ {row.reset}</span> : null}
      {row.day !== null ? <span className="chat-quota-day">{row.day}/7</span> : null}
    </span>
  )
}
