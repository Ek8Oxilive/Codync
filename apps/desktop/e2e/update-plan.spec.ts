import { test, expect } from '@playwright/test'
import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fixtureCommand } from './fixture-command.ts'
import { api, attach, typeMessage } from './sandbox.ts'

// Records every request in `requests.jsonl` in the bot's folder (host/tests/fixtures/instructions_agent.py).
// Playwright loads specs as CommonJS here, so `__dirname` is defined.
const agent = join(resolve(__dirname, '../../..'), 'host/tests/fixtures/instructions_agent.py')

const ASKED = 'The user turned Update plan on'

test('Update plan asks for the checklist and keeps an open one above the box', async () => {
  const { browser, page } = await attach()
  const name = `Update plan ${Date.now()}`
  let botId: string | undefined
  try {
    const { bot } = await api<{ bot: { id: string; cwd: string } }>(page, 'createBot', {
      name, backend: 'custom', command: fixtureCommand(agent), connectors: [], skills: [], notify: false,
    })
    botId = bot.id
    const prompt = (word: string) => readFileSync(join(bot.cwd, 'requests.jsonl'), 'utf8').split('\n')
      .filter((line) => line.includes('"session/prompt"') && line.includes(word)).join('\n')
    const said = async () => {
      const { entries } = await api<{ entries: { kind: string; data: { text?: string; final?: boolean } }[] }>(page, 'history', { botId })
      return { users: entries.filter((e) => e.kind === 'user').map((e) => e.data.text), replies: entries.filter((e) => e.data.final).length }
    }
    await page.locator('.roster-row', { hasText: name }).click()
    const toggle = page.locator('.composer-plan')
    await expect(toggle).toHaveAttribute('aria-pressed', 'false')

    await typeMessage(page, 'msg-alpha')
    await expect.poll(async () => (await said()).replies).toBe(1)
    expect(prompt('msg-alpha')).not.toContain(ASKED)

    await toggle.click()
    await expect(toggle).toHaveAttribute('aria-pressed', 'true')
    await typeMessage(page, 'msg-bravo')
    await expect.poll(async () => (await said()).replies).toBe(2)
    expect(prompt('msg-bravo')).toContain(ASKED)
    await api(page, 'chatCall', { botId, name: 'update_plan', arguments: { items: [{ content: 'Read it', status: 'completed' }, { content: 'Write it', status: 'pending' }] } })
    const card = page.locator('.chat-plan')
    await expect(card).toContainText('Write it')

    // A turn that writes no list: the open one stays.
    await typeMessage(page, 'msg-charlie')
    await expect.poll(async () => (await said()).replies).toBe(3)
    await expect(card).toContainText('Write it')
    await page.screenshot({ path: join(resolve(__dirname, '..'), 'test-results/update-plan-on.png') })

    // Off: as before, an older turn's list leaves, and the next message isn't asked.
    await toggle.click()
    await expect(card).toHaveCount(0)
    await typeMessage(page, 'msg-delta')
    await expect.poll(async () => (await said()).replies).toBe(4)
    expect(prompt('msg-delta')).not.toContain(ASKED)
    expect((await said()).users).toEqual(['msg-alpha', 'msg-bravo', 'msg-charlie', 'msg-delta'])
  } finally {
    if (botId) await api(page, 'deleteBot', { botId }).catch(() => {})
    await browser.close()
  }
})
