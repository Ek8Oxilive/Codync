import assert from 'node:assert/strict'
import { test } from 'node:test'
import { chooserKey, chooserOwner, type KeyPress } from './chooser-keys.ts'
import { PANEL_VIEWS } from './panel-layout.ts'

const press = (key: string, more: Partial<KeyPress> = {}): KeyPress =>
  ({ key, metaKey: false, ctrlKey: false, altKey: false, repeat: false, isComposing: false, defaultPrevented: false, ...more })

test("each view's letter opens it, in either case", () => {
  for (const view of PANEL_VIEWS) {
    assert.equal(chooserKey(press(view.key), PANEL_VIEWS)?.id, view.id)
    assert.equal(chooserKey(press(view.key.toUpperCase()), PANEL_VIEWS)?.id, view.id)
  }
})

test('a shortcut, a held key, composed text or an answered press opens nothing', () => {
  for (const more of [{ metaKey: true }, { ctrlKey: true }, { altKey: true }, { repeat: true }, { isComposing: true }, { defaultPrevented: true }])
    assert.equal(chooserKey(press('t', more), PANEL_VIEWS), undefined)
  assert.equal(chooserKey(press('z'), PANEL_VIEWS), undefined)
  assert.equal(chooserKey(press('Enter'), PANEL_VIEWS), undefined)
})

test('the focused chooser answers, else the first', () => {
  assert.equal(chooserOwner(['first', 'second'], 'second'), 'second')
  assert.equal(chooserOwner(['first', 'second'], null), 'first')
  assert.equal(chooserOwner(['second'], 'first'), 'second')
  assert.equal(chooserOwner([], null), undefined)
})
