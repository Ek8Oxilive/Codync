import { useState } from 'react'
import { commentMessage, type Changes, type ChangesScope } from '@shared/changes'
import { isWorkingIn, type Bot } from '@shared/models'
import type { WorkTask } from '@shared/work'
import { IconButton, SegmentedChoice, Spinner } from '../../components/Controls'
import { HStack, VStack } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { useScreenViewed } from '../../store/analytics'
import { DiffFile, Quiet } from './DiffFile'
import { useHostRead } from './use-host-read'

/**
 * What changed in the folder the bot works in, or `thread`'s: not committed yet, or everything on its branch. Read
 * only; a click on a line writes a comment about it, sent to the bot as a message. Read again each time the bot starts
 * or stops working there.
 */
export function ChangesTab({ bot, thread }: { bot: Bot; thread?: WorkTask }) {
  const tr = useTr()
  const at = thread?.thread ?? bot.id
  const [scope, setScope] = useState<ChangesScope>('uncommitted')
  const { answer: changes, loading, error, reload } = useHostRead<Changes>('botChanges', { botId: at, scope }, isWorkingIn(bot, at))
  useScreenViewed('bot_changes')
  return (
    <VStack gap={10} className="changes-tab">
      <HStack gap={8}>
        <SegmentedChoice selection={scope} onChange={setScope} options={[{ id: 'uncommitted', label: tr('Uncommitted') }, { id: 'branch', label: tr('Branch') }]} />
        <span className="changes-space" />
        {loading ? <Spinner size={12} /> : <IconButton title="Refresh" icon="arrow.clockwise" size={24} onClick={reload} />}
      </HStack>
      {changes?.branch ? <Text size="caption" tone="tertiary" mono truncate>{changes.base ? `${changes.base} → ${changes.branch}` : changes.branch}</Text> : null}
      {error ? <Text size="caption" tone="danger" lines={3}>{error}</Text>
        : !changes ? null
        : !changes.repo ? <Quiet text={tr('This folder is not in a git repository.')} />
        : scope === 'branch' && !changes.base ? <Quiet text={tr('No default branch to compare with.')} />
        : changes.files.length === 0 ? <Quiet text={tr('No changes.')} />
        : changes.files.map((file) => <DiffFile key={`${at}/${scope}/${file.path}`} bot={bot} thread={thread} file={file} message={commentMessage} />)}
      {changes?.truncated ? <Quiet text={tr('Some changes are too large to show here.')} /> : null}
    </VStack>
  )
}
