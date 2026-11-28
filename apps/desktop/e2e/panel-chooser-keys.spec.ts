import { test, expect } from '@playwright/test'
import { api, attach, echoBot, setPref, withPrefs } from './sandbox.ts'

// While the panel shows its chooser, a view's letter opens it wherever the focus is, except where one types.
test("the panel chooser's keys open their view without taking typed text", async () => {
  test.setTimeout(120_000)
  const { browser, page } = await attach()
  await setPref(page, 'macAccountOnboardingCompleted', true)
  await setPref(page, 'withoutAccount', true)
  const restore = await withPrefs(page, { appLanguage: 'en', listHidden: false, panelLayout: [{ tabs: [], shown: null }] })
  const name = `Chooser keys ${Date.now()}`
  let botId: string | undefined
  try {
    botId = (await echoBot(page, name)).id
    await page.locator('.roster-row', { hasText: name }).first().click()
    // Opened from the window's bar: the focus stays on that button, outside the panel.
    await page.locator('.title-pill').click()
    const panel = page.locator('.side-panel .details-panel')
    const tabs = panel.locator('.panel-tabs-row').first().getByRole('tab')
    const chooser = panel.locator('.panel-chooser')
    await expect(chooser).toBeVisible()
    // A letter typed in the message box is text.
    const composer = page.locator('.chat-view textarea, .chat-view [contenteditable="true"]').first()
    await composer.click()
    await page.keyboard.type('gt')
    await expect(chooser).toBeVisible()
    await expect(tabs).toHaveCount(0)
    await page.keyboard.press('Backspace')
    await page.keyboard.press('Backspace')

    const views = [['d', 'Details'], ['c', 'Computer'], ['l', 'Library'], ['m', 'Memory'], ['s', 'Settings'], ['b', 'Browser'], ['t', 'Terminal'], ['g', 'Changes']] as const
    for (const [key, label] of views) {
      // Nothing has the focus, as after the last tab closes.
      await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
      await page.keyboard.press(key)
      await expect(tabs).toHaveText([label])
      await panel.getByRole('button', { name: `Close ${label}`, exact: true }).click()
      await expect(chooser).toBeVisible()
    }
    // Right after a tab closed, without touching the focus.
    await page.keyboard.press('g')
    await expect(tabs).toHaveText(['Changes'])
    await panel.getByRole('button', { name: 'Close Changes', exact: true }).click()
    // The focus on a button of the window's bar.
    await page.locator('.title-pill').focus()
    await page.keyboard.press('Shift+T')
    await expect(tabs).toHaveText(['Terminal'])
    await panel.getByRole('button', { name: 'Close Terminal', exact: true }).click()
    // A closed panel opens nothing.
    await page.locator('.title-pill').click()
    await expect(chooser).toBeHidden()
    await page.keyboard.press('g')
    await page.locator('.title-pill').click()
    await expect(chooser).toBeVisible()
    await expect(tabs).toHaveCount(0)
  } finally {
    await restore()
    if (botId) await api(page, 'deleteBot', { botId }).catch(() => {})
    await browser.close()
  }
})
