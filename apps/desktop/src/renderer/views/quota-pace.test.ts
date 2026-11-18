import assert from 'node:assert/strict'
import test from 'node:test'
import type { UsageWindow } from '../../shared/models.ts'
import { quotaLevel, weekPace } from './usage/quota-pace.ts'

const DAY = 86_400_000
const now = Date.UTC(2026, 10, 18, 12)
const win = (label: string, resetsAt?: number): UsageWindow => ({ id: label, label, percent: 10, resetsAt })

test('a model-named week has a day and a pace, a 5-hour window none', () => {
  assert.deepEqual(weekPace(win('Gemini 7d', now + 5.5 * DAY), now), { day: 2, pace: 28.6 })
  assert.deepEqual(weekPace(win('Weekly', now + 5.5 * DAY), now), { day: 2, pace: 28.6 })
  assert.equal(weekPace(win('Gemini 5h', now + 3_600_000), now), null)
})

test('a week with no reset (Argon) has no pace', () => {
  assert.equal(weekPace(win('Argon Weekly'), now), null)
})

test('the level follows the pace, or fixed shares without one', () => {
  assert.equal(quotaLevel(10, 28.6), 'ok')
  assert.equal(quotaLevel(25, 28.6), 'warn')
  assert.equal(quotaLevel(40, 28.6), 'over')
  assert.equal(quotaLevel(75, null), 'warn')
  assert.equal(quotaLevel(95, null), 'over')
})
