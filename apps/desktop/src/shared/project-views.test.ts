import assert from 'node:assert/strict'
import { test } from 'node:test'
import { hasProjectViews, pullCommentMessage, pullLink, pullState, scriptGroups, unchanged, type Script } from './project-views.ts'

const script = (folder: string, name: string, digest = 'd'): Script =>
  ({ kind: 'npm', folder, name, body: '', digest, command: `npm run ${name}`, line: `npm run ${name}` })

test('the tabs are for a computer reached from itself, on a host that reads them', () => {
  assert.equal(hasProjectViews('2.54.0', true), true)
  assert.equal(hasProjectViews('2.54.0', false), false)
  assert.equal(hasProjectViews('2.53.0', true), false)
  assert.equal(hasProjectViews(undefined, true), false)
})

test('a pull request says how it stands, and opens only on github.com', () => {
  assert.equal(pullState({ state: 'OPEN', isDraft: true }), 'Draft')
  assert.equal(pullState({ state: 'OPEN', isDraft: false }), 'Still open')
  assert.equal(pullState({ state: 'MERGED', isDraft: false }), 'Merged')
  assert.equal(pullState({ state: 'CLOSED', isDraft: true }), 'Closed')
  assert.equal(pullLink('https://github.com/me/site/pull/1'), 'https://github.com/me/site/pull/1')
  for (const url of ['javascript:alert(1)', 'https://github.com.evil.test/x', 'http://github.com/x', 'file:///etc/passwd']) assert.equal(pullLink(url), null)
})

test('a comment on a pull request names it before the line', () => {
  const sent = pullCommentMessage(7, 'a.ts', { number: 3, removed: false, text: 'x' }, ' why ')
  assert.equal(sent, 'Pull request #7\na.ts:3\n```\nx\n```\nwhy')
})

test('scripts are grouped by folder, and one that changed may not run', () => {
  assert.deepEqual(scriptGroups([script('', 'a'), script('web', 'b'), script('', 'c')]).map((g) => [g.folder, g.scripts.map((s) => s.name)]), [['', ['a', 'c']], ['web', ['b']]])
  const shown = script('web', 'dev')
  assert.ok(unchanged(shown, [script('web', 'dev')]))
  assert.equal(unchanged(shown, [script('web', 'dev', 'other')]), undefined)
  assert.equal(unchanged(shown, [script('', 'dev')]), undefined)
})
