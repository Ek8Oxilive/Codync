import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { test, expect } from '@playwright/test'
import { api, attach, echoBot, setPref, withPrefs } from './sandbox.ts'

// The Changes tab shows the git diff of the bot's folder; a comment on a line goes to the bot. The Terminal opens there.
test("a bot's changes show, take a comment, and its terminal opens in the same folder", async () => {
  test.setTimeout(120_000)
  const { browser, page } = await attach()
  await setPref(page, 'macAccountOnboardingCompleted', true)
  await setPref(page, 'withoutAccount', true)
  const restore = await withPrefs(page, { listHidden: false, panelLayout: [{ tabs: [], shown: null }] })
  const name = `Changes ${Date.now()}`
  let botId: string | undefined
  try {
    const bot = await echoBot(page, name)
    botId = bot.id
    const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', ...args], { cwd: bot.cwd })
    git('init', '-q', '-b', 'main')
    writeFileSync(join(bot.cwd, 'notes.txt'), 'one\ntwo\n')
    git('add', 'notes.txt')
    git('commit', '-qm', 'first')
    writeFileSync(join(bot.cwd, 'notes.txt'), 'one\nchanged-line\n')
    await page.locator('.roster-row', { hasText: name }).first().click()
    await page.locator('.title-pill').click()
    const panel = page.locator('.side-panel .details-panel')
    const pick = async (view: string) => {
      await panel.getByRole('button', { name: 'Open a view', exact: true }).first().click()
      await panel.locator('.panel-choice', { hasText: view }).click()
    }
    await pick('Changes')
    await panel.locator('.changes-file', { hasText: 'notes.txt' }).click()
    await panel.locator('.diff-pick', { hasText: '+changed-line' }).click()
    await page.screenshot({ path: 'test-results/changes-tab.png' })
    await panel.locator('.changes-comment-field').fill('why this line?')
    await panel.locator('.changes-comment-field').press('Enter')
    await expect(page.locator('.chat-view').first().getByText('why this line?').first()).toBeVisible({ timeout: 15_000 })
    await pick('Terminal')
    await expect(panel.locator('.terminal-tab .xterm')).toBeVisible({ timeout: 15_000 })
    await page.keyboard.type('cat notes.txt\n')
    await expect(panel.locator('.terminal-tab')).toContainText('changed-line', { timeout: 15_000 })
    await page.screenshot({ path: 'test-results/changes-terminal.png' })
  } finally {
    await restore()
    if (botId) await api(page, 'deleteBot', { botId }).catch(() => {})
    await browser.close()
  }
})
