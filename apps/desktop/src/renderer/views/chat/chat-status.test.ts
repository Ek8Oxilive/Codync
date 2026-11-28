import assert from 'node:assert/strict'
import { test } from 'node:test'
import { normalizeBot, type Entry, type Usage } from '../../../shared/models.ts'
import { botQuotaRows, currentPlan, quotaRows, untilShort } from './chat-status.ts'

const entry = (seq: number, kind: string, turn: number, data: Record<string, unknown> = {}): Entry =>
  ({ id: `e${seq}`, seq, botId: 'b', rev: seq, kind, turn, data, createdAt: 0, updatedAt: 0 }) as Entry

const items = (...statuses: string[]) => statuses.map((status, i) => ({ content: `step ${i + 1}`, status }))

test('the checklist is the latest turn\'s plan while the bot works or something is open', () => {
  const entries = [entry(1, 'user', 1), entry(2, 'plan', 1, { entries: items('completed', 'in_progress', 'pending') })]
  const plan = currentPlan(entries, true)
  assert.equal(plan?.done, 1)
  assert.equal(plan?.items.length, 3)
  assert.equal(currentPlan(entries, false)?.done, 1, 'an open plan stays while the bot rests')
})

test('a finished plan leaves once the bot is idle, and an older turn\'s plan never shows', () => {
  const done = [entry(1, 'plan', 1, { entries: items('completed', 'completed') })]
  assert.equal(currentPlan(done, false), null)
  assert.equal(currentPlan(done, true)?.done, 2, 'still on screen while the bot is finishing')
  const older = [...done, entry(2, 'user', 2), entry(3, 'agent', 2)]
  assert.equal(currentPlan(older, true), null, 'the next turn wrote no plan')
  assert.equal(currentPlan([entry(1, 'plan', 1, { entries: [] })], true), null, 'an empty plan')
  assert.equal(currentPlan([], true), null)
})

test('the last plan of the turn wins', () => {
  const entries = [entry(1, 'plan', 3, { entries: items('pending') }), entry(2, 'plan', 3, { entries: items('completed', 'pending') })]
  assert.equal(currentPlan(entries, false)?.items.length, 2)
})

test('with Update plan on, the last open plan stays through the turns that write none', () => {
  const open = [entry(1, 'plan', 1, { entries: items('completed', 'pending') }), entry(2, 'user', 2), entry(3, 'agent', 2)]
  assert.equal(currentPlan(open, false), null, 'off: as before')
  assert.equal(currentPlan(open, false, true)?.done, 1, 'between messages, background work included')
  assert.equal(currentPlan(open, true, true)?.done, 1, 'while the next turn runs')
  const finished = [...open, entry(4, 'plan', 2, { entries: items('completed', 'completed') })]
  assert.equal(currentPlan(finished, false, true), null, 'the newer, finished list leaves; the older open one stays gone')
  const old = [entry(1, 'plan', 1, { entries: items('completed') }), entry(2, 'user', 2)]
  assert.equal(currentPlan(old, true, true), null, 'a finished list never comes back')
  const cleared = [...open, entry(4, 'plan', 2, { entries: [] })]
  assert.equal(currentPlan(cleared, false, true), null, 'an empty list clears it')
})

test('time left reads 2h55, 45m or 3d', () => {
  const now = 1_000_000_000_000
  assert.equal(untilShort(now + (2 * 3600 + 55 * 60) * 1000, now), '2h55')
  assert.equal(untilShort(now + 45 * 60 * 1000, now), '45m')
  assert.equal(untilShort(now + (3 * 24 + 2) * 3600 * 1000, now), '3d')
  assert.equal(untilShort(now + (47 * 60 + 30) * 60 * 1000, now), '1d', 'a day or more reads in days')
  assert.equal(untilShort(now + (48 * 60) * 60 * 1000, now), '2d')
  assert.equal(untilShort(now + (23 * 60 + 59) * 60 * 1000, now), '23h59', 'under a day reads in hours')
  assert.equal(untilShort(now - 5000, now), '0m')
})

const now = Date.UTC(2026, 10, 15, 12, 0, 0)
const usage: Usage = {
  providers: [
    {
      id: 'claude',
      name: 'Claude',
      source: 'test',
      updatedAt: 0,
      windows: [
        { id: 'five', label: '5-hour', percent: 59, resetsAt: now + (2 * 60 + 55) * 60_000 },
        { id: 'week', label: 'Weekly', percent: 26, resetsAt: now + 6 * 86_400_000 + 3_600_000 },
        { id: 'opus', label: 'Weekly · Opus', percent: 10, resetsAt: now + 6 * 86_400_000 },
        { id: 'tokens', label: 'Today', percent: 0, text: '12k tokens' },
      ],
      loginProfiles: [{ id: 'perso', name: 'Perso', updatedAt: 0, windows: [{ id: 'five', label: '5-hour', percent: 95, resetsAt: now + 600_000 }] }],
    },
  ],
}

test('a bot shows its login\'s limits: the default login\'s, or its profile\'s', () => {
  const rows = quotaRows(usage, 'claude', null, now)
  assert.deepEqual(rows.map((r) => [r.title, r.percent, r.reset]), [['Session', 59, '2h55'], ['Week', 26, '6d'], ['Opus', 10, '6d']], 'notes are not limits')
  const perso = quotaRows(usage, 'claude', 'perso', now)
  assert.deepEqual(perso.map((r) => [r.title, r.percent, r.level, r.reset]), [['Session', 95, 'over', '10m']])
  assert.deepEqual(quotaRows(usage, 'claude', 'unknown', now), [], 'a profile with no reading shows nothing')
  assert.deepEqual(quotaRows(usage, 'codex', null, now), [], 'another agent')
})

test('each row names its provider, whose color tints its bar', () => {
  assert.deepEqual([...new Set(quotaRows(usage, 'claude', null, now).map((r) => r.provider))], ['claude'])
})

test('the week carries its day and the share a steady pace allows', () => {
  const [, week] = quotaRows(usage, 'claude', null, now)
  assert.equal(week.day, 1)
  assert.equal(week.pace, 14.3)
  assert.equal(week.level, 'over', '26% on the first day is ahead of 14.3%')
  const later = quotaRows(usage, 'claude', null, now + 3 * 86_400_000)[1]
  assert.equal(later.day, 4)
  assert.equal(later.pace, 57.1)
  assert.equal(later.level, 'ok')
  const near = { ...usage, providers: [{ ...usage.providers[0], windows: [{ id: 'w', label: 'Weekly', percent: 45, resetsAt: now + 3 * 86_400_000 + 1000 }] }] }
  assert.equal(quotaRows(near, 'claude', null, now)[0].level, 'warn', 'within a quarter of the allowance')
})

test('the session turns amber from 70% and red from 90%', () => {
  const level = (percent: number) => quotaRows({ providers: [{ ...usage.providers[0], windows: [{ id: 'f', label: '5-hour', percent }] }] }, 'claude', null, now)[0].level
  assert.deepEqual([level(10), level(70), level(89), level(90)], ['ok', 'warn', 'warn', 'over'])
})

test('a bot on a fallback shows the limits of the agent and login answering, not its own', () => {
  const at = Date.now()
  const withCodex: Usage = {
    providers: [
      { id: 'claude', name: 'Claude', source: 'test', updatedAt: 0, windows: [{ id: 'five', label: '5-hour', percent: 59, resetsAt: at + 600_000 }],
        loginProfiles: [{ id: 'perso', name: 'Perso', updatedAt: 0, windows: [{ id: 'five', label: '5-hour', percent: 95, resetsAt: at + 600_000 }] }] },
      { id: 'codex', name: 'Codex', source: 'test', updatedAt: 0, windows: [{ id: 'five', label: '5-hour', percent: 33, resetsAt: at + 600_000 }] },
    ],
  }
  const own = normalizeBot({ id: 'b', backend: 'claude' })
  assert.equal(botQuotaRows(withCodex, own, at)[0].percent, 59)
  const onCodex = normalizeBot({ id: 'b', backend: 'claude', agentStep: { step: 1, agent: 'codex', model: null, since: at, reason: 'usageLimit' } })
  assert.equal(botQuotaRows(withCodex, onCodex, at)[0].percent, 33, 'the fallback agent answers')
  const onOtherLogin = normalizeBot({ id: 'b', backend: 'claude', agentStep: { step: 1, agent: 'claude', loginProfile: 'perso', model: null, since: at, reason: 'usageLimit' } })
  assert.equal(botQuotaRows(withCodex, onOtherLogin, at)[0].percent, 95, 'another login of the same agent')
  const noReading = normalizeBot({ id: 'b', backend: 'claude', agentStep: { step: 1, agent: 'gemini', model: null, since: at, reason: 'usageLimit' } })
  assert.deepEqual(botQuotaRows(withCodex, noReading, at), [], "no reading for the fallback agent: not the first agent's")
})

test('a week named for its model carries its day and pace like the week; a 5-hour window has none', () => {
  const gemini = {
    ...usage,
    providers: [
      {
        ...usage.providers[0],
        id: 'antigravity',
        windows: [
          { id: 'five_hour', label: 'Gemini 5h', percent: 2, resetsAt: now + 3_600_000 },
          { id: 'seven_day', label: 'Gemini 7d', percent: 30, resetsAt: now + 5 * 86_400_000 + 1000 },
          { id: 'argon', label: 'Argon Weekly', percent: 0 },
        ],
      },
    ],
  }
  const [five, week, argon] = quotaRows(gemini, 'antigravity', null, now)
  assert.equal(five.day, null)
  assert.equal(five.pace, null)
  assert.equal(week.title, 'Gemini 7d')
  assert.equal(week.day, 2)
  assert.equal(week.pace, 28.6)
  assert.equal(week.level, 'over')
  assert.equal(argon.day, null, 'no reset time reported, so no day')
})
