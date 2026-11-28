import assert from 'node:assert/strict'
import { test } from 'node:test'
import { commentMessage, hasChanges, numberedLines } from './changes.ts'

test('a patch numbers new, removed and kept lines from its hunk headers', () => {
  const lines = numberedLines('@@ -3,3 +3,3 @@ fn main\n kept\n-old\n+new\n kept too\n@@ -20 +20 @@\n-x\n\\ No newline at end of file\n+y\n')
  assert.deepEqual(lines.map((l) => l && [l.number, l.removed, l.text]), [
    null, [3, false, 'kept'], [4, true, 'old'], [4, false, 'new'], [5, false, 'kept too'],
    null, [20, true, 'x'], null, [20, false, 'y'],
  ])
})

test('a comment says where it is and quotes the line', () => {
  assert.equal(commentMessage('src/a.rs', { number: 4, removed: false, text: 'let x = 1;' }, '  why?  '), 'src/a.rs:4\n```\nlet x = 1;\n```\nwhy?')
  assert.equal(commentMessage('a.md', { number: 2, removed: true, text: '```' }, 'keep'), 'a.md:2 (−)\n````\n-```\n````\nkeep')
})

test('only a host from the version that reads changes offers the tab', () => {
  assert.equal(hasChanges('2.53.0'), false)
  assert.equal(hasChanges('2.54.0'), true)
  assert.equal(hasChanges(undefined), false)
})
