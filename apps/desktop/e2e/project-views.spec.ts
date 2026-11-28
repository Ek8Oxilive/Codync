import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test, expect } from '@playwright/test'
import { api, attach, echoBot, setPref, withPrefs } from './sandbox.ts'

const makefile = (seconds: number) => `hello:\n\techo ran-from-$$((40+2))\n\nwait:\n\texec sleep ${seconds}\n`

// The Scripts tab lists the project's scripts and runs one only when clicked; Pull requests says why it has none.
test("a bot's scripts run on a click, in a terminal or as a dev server", async () => {
  test.setTimeout(120_000)
  const { browser, page } = await attach()
  await setPref(page, 'macAccountOnboardingCompleted', true)
  await setPref(page, 'withoutAccount', true)
  const restore = await withPrefs(page, { appLanguage: 'en', listHidden: false, panelLayout: [{ tabs: [], shown: null }] })
  const name = `Project views ${Date.now()}`
  let botId: string | undefined
  try {
    const bot = await echoBot(page, name)
    botId = bot.id
    writeFileSync(join(bot.cwd, 'Makefile'), makefile(60))
    await page.locator('.roster-row', { hasText: name }).first().click()
    await page.locator('.title-pill').click()
    const panel = page.locator('.side-panel .details-panel')
    const tabs = panel.locator('.panel-tabs-row').first().getByRole('tab')
    await expect(panel.locator('.panel-chooser')).toBeVisible()
    await page.keyboard.press('r')
    await expect(tabs).toHaveText(['Scripts'])
    await expect(panel.locator('.script-row')).toHaveCount(2)
    await page.screenshot({ path: 'test-results/scripts-tab.png' })

    // Changed since it was listed: it doesn't run, and the list is read again.
    writeFileSync(join(bot.cwd, 'Makefile'), makefile(61))
    const start = panel.getByRole('button', { name: 'Start wait as a dev server', exact: true })
    await start.click()
    await expect(panel.getByText(/changed since it was listed/)).toBeVisible()
    await expect(panel.locator('.dev-server-row')).toHaveCount(0)
    await expect(panel.locator('.script-row', { hasText: 'make wait' })).toContainText('sleep 61')
    await start.click()
    await expect(panel.locator('.dev-server-row')).toHaveCount(1, { timeout: 15_000 })
    await page.screenshot({ path: 'test-results/scripts-server.png' })

    await panel.getByRole('button', { name: 'Run hello in a terminal', exact: true }).click()
    await expect(tabs).toHaveText(['Scripts', 'Terminal'])
    await expect(panel.locator('.terminal-tab')).toContainText('ran-from-42', { timeout: 15_000 })

    execFileSync('git', ['init', '-q', '-b', 'main'], { cwd: bot.cwd })
    await panel.getByRole('button', { name: 'Open a view', exact: true }).first().click()
    await page.keyboard.press('p')
    await expect(panel.getByText('This repository has no remote on GitHub.')).toBeVisible()
  } finally {
    await restore()
    if (botId) await api(page, 'deleteBot', { botId }).catch(() => {})
    await browser.close()
  }
})
