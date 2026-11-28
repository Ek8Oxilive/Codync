import { useRef, useState } from 'react'
import type { Bot } from '@shared/models'
import { multiView } from '@shared/panel-layout'
import { toBase64, type HostClient } from '../../client/host-client'
import { IconButton } from '../../components/Controls'
import { Text } from '../../components/Text'
import { useHostTerminal } from '../../components/use-host-terminal'
import { useTr } from '../../lib/use-language'
import './terminal-tab.css'

/** What the next terminal of a tab is given to run, once it is open. */
const toType = new Map<string, string>()
/** Has the terminal of `tab`, a new one, run `line`. */
export const typeInTerminal = (tab: string, line: string) => void toType.set(tab, line)

/** Ends the shells of tab `tab` when it is a terminal's, on every bot it was shown for (`botTerminalClose`). */
export function closeTerminal(client: HostClient | null, tab: string) {
  if (multiView(tab) !== 'terminal') return
  void client?.call('botTerminalClose', { tab }).catch((error: unknown) => console.warn('Could not end a terminal', error))
}

/**
 * One of the bot's terminals (`tab`): the user's own shell on the bot's computer, in its folder or `thread`'s (`botTerminal`). It keeps
 * running while the tab is away and shows again as it was, and ends when the tab closes; once it exits, a click opens a new one.
 */
export function TerminalTab({ bot, thread, tab }: { bot: Bot; thread?: string | null; tab: string }) {
  const tr = useTr()
  const surface = useRef<HTMLDivElement>(null)
  const [run, setRun] = useState(0)
  // A thread is a bot of its own on the host: its terminal opens in the thread's folder (a worktree, say).
  const at = thread ?? bot.id
  const { exitCode, error } = useHostTerminal(surface, `${at}/${tab}/${run}`, {
    open: async (client, cols, rows) => {
      // Taken at once: showing the tab again, or a new terminal after a failed one, must not run it.
      const line = toType.get(tab)
      toType.delete(tab)
      const { term } = await client.call<{ term: string }>('botTerminal', { botId: at, tab, cols, rows })
      if (line) await client.call('termInput', { term, data: toBase64(new TextEncoder().encode(`${line}\r`)) })
      return term
    },
    closeOnLeave: false,
  })
  return (
    <div className="terminal-tab">
      <div ref={surface} className="terminal-tab-surface" />
      {error || exitCode !== null ? (
        <div className="terminal-tab-ended">
          <Text size="caption" tone={error ? 'danger' : 'tertiary'} grow lines={2}>{error ?? (exitCode === 0 ? tr('Finished.') : tr('Ended with an error ({code}).').replaceAll('{code}', () => String(exitCode)))}</Text>
          <IconButton title="New terminal" icon="arrow.clockwise" size={24} onClick={() => setRun((n) => n + 1)} />
        </div>
      ) : null}
    </div>
  )
}
