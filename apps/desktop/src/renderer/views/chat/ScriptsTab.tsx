import { useState } from 'react'
import { scriptGroups, scriptKey, unchanged, type Script, type Scripts } from '@shared/project-views'
import type { Bot } from '@shared/models'
import type { WorkTask } from '@shared/work'
import { IconButton, Spinner } from '../../components/Controls'
import { HStack, VStack } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { analytics, useScreenViewed } from '../../store/analytics'
import { useStore } from '../../store/context'
import { DevServersSection } from './DevServersSection'
import { Quiet } from './DiffFile'
import { useHostRead } from './use-host-read'
import './project-views.css'

/**
 * The scripts of the project the bot works in, or `thread`'s (`package.json` and the like). Nothing runs until one of
 * a row's buttons is clicked: in a new terminal (`runInTerminal`), or as a dev server the computer keeps running,
 * listed above. A script that changed since it was shown doesn't run: the list is read again.
 */
export function ScriptsTab({ bot, thread, runInTerminal }: { bot: Bot; thread?: WorkTask; runInTerminal?: (line: string) => void }) {
  const tr = useTr()
  const store = useStore()
  const at = thread?.thread ?? bot.id
  const { answer, loading, error, reload } = useHostRead<Scripts>('botScripts', { botId: at })
  const [starting, setStarting] = useState<string | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  useScreenViewed('bot_scripts')

  const run = async (script: Script, action: () => Promise<void>) => {
    setStarting(scriptKey(script))
    setFailed(null)
    try {
      await action()
    } catch (e) {
      setFailed(e instanceof Error ? e.message : String(e))
      reload()
    } finally {
      setStarting(null)
    }
  }
  const inTerminal = (script: Script) => run(script, async () => {
    const now = await (await store.ready()).call<Scripts>('botScripts', { botId: at })
    const same = unchanged(script, now.scripts)
    if (!same) throw new Error(tr('The script changed since it was listed. Check it and run it again.'))
    analytics.track({ event: 'script_run_in_terminal', thread: !!thread?.thread })
    runInTerminal?.(same.line)
  })
  const asServer = (script: Script) => run(script, async () => {
    const { kind, folder, name, digest } = script
    await (await store.ready()).call('botScriptStart', { botId: at, kind, folder, name, digest })
  })

  return (
    <VStack gap={10} className="changes-tab">
      <DevServersSection bot={bot} />
      <HStack gap={8}>
        <Text size="caption" tone="tertiary" lines={2} grow>{tr('Scripts run on the computer, outside the bot’s sandbox. Read one before running it.')}</Text>
        {loading ? <Spinner size={12} /> : <IconButton title="Refresh" icon="arrow.clockwise" size={24} onClick={reload} />}
      </HStack>
      {failed ?? error ? <Text size="caption" tone="danger" lines={3}>{failed ?? error}</Text> : null}
      {answer && answer.scripts.length === 0 ? <Quiet text={tr('No scripts found in this folder.')} /> : null}
      {scriptGroups(answer?.scripts ?? []).map((group) => (
        <VStack key={group.folder} gap={4}>
          {group.folder ? <Text size="caption" tone="tertiary" mono truncate>{group.folder}</Text> : null}
          <VStack className="outlined-card">
            {group.scripts.map((script) => (
              <HStack key={scriptKey(script)} gap={4} className="project-row script-row">
                <VStack as="span" gap={2} grow>
                  <Text size="body" tone="text" truncate title={script.command}>{script.command}</Text>
                  {script.body ? <Text size="caption" tone="tertiary" mono lines={3} className="pull-text" title={script.body}>{script.body}</Text> : null}
                </VStack>
                {starting === scriptKey(script) ? <Spinner size={12} /> : null}
                {runInTerminal ? <IconButton title={tr('Run {name} in a terminal').replaceAll('{name}', () => script.name)} icon="terminal" size={24} disabled={starting !== null} onClick={() => void inTerminal(script)} /> : null}
                <IconButton title={tr('Start {name} as a dev server').replaceAll('{name}', () => script.name)} icon="play.fill" size={24} disabled={starting !== null} onClick={() => void asServer(script)} />
              </HStack>
            ))}
          </VStack>
        </VStack>
      ))}
      {answer?.truncated ? <Quiet text={tr('Some scripts are left out.')} /> : null}
    </VStack>
  )
}
