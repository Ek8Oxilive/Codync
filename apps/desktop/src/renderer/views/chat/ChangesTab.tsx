import { useState } from 'react'
import { commentMessage, numberedLines, type ChangedLine, type ChangesScope, type FileChange } from '@shared/changes'
import { isWorkingIn, type Bot } from '@shared/models'
import type { WorkTask } from '@shared/work'
import { Disclosure, IconButton, SegmentedChoice, Spinner } from '../../components/Controls'
import { HStack, VStack } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { analytics, useScreenViewed } from '../../store/analytics'
import { useStore } from '../../store/context'
import { DiffView } from './PermissionCard'
import { useChanges } from './use-changes'
import './changes-tab.css'

/** A diff longer than this shows its first lines only: the page stays quick. */
const SHOWN_LINES = 1000

/**
 * What changed in the folder the bot works in, or `thread`'s: not committed yet, or everything on its branch. Read
 * only; a click on a line writes a comment about it, sent to the bot as a message.
 */
export function ChangesTab({ bot, thread }: { bot: Bot; thread?: WorkTask }) {
  const tr = useTr()
  const at = thread?.thread ?? bot.id
  const [scope, setScope] = useState<ChangesScope>('uncommitted')
  const { changes, loading, error, reload } = useChanges(at, scope, isWorkingIn(bot, at))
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
        : changes.files.map((file) => <ChangedFile key={`${at}/${scope}/${file.path}`} bot={bot} thread={thread} file={file} />)}
      {changes?.truncated ? <Quiet text={tr('Some changes are too large to show here.')} /> : null}
    </VStack>
  )
}

function Quiet({ text }: { text: string }) {
  return <Text as="div" size="body" tone="secondary" className="changes-quiet">{text}</Text>
}

/** One file, folded to its path and counts until opened; then its lines, and the comment on the one picked. */
function ChangedFile({ bot, thread, file }: { bot: Bot; thread?: WorkTask; file: FileChange }) {
  const tr = useTr()
  const [open, setOpen] = useState(false)
  const [picked, setPicked] = useState<number | null>(null)
  const line = open && picked !== null ? numberedLines(file.patch)[picked] : null
  const cut = file.truncated || file.patch.split('\n').length > SHOWN_LINES
  const note = file.binary ? tr('Binary file') : cut ? tr('Too large to show in full') : null
  return (
    <Disclosure
      expanded={open}
      onToggle={() => setOpen((o) => !o)}
      label={
        <HStack gap={6} className="changes-file" title={file.path}>
          <Text size="caption" mono truncate grow>{file.path}</Text>
          <Text size="caption" tone="added" tabular>+{file.added}</Text>
          <Text size="caption" tone="removed" tabular>−{file.removed}</Text>
        </HStack>
      }
    >
      <VStack gap={6}>
        {note ? <Text size="caption" tone="tertiary">{note}</Text> : null}
        {file.patch ? <DiffView diff={file} limit={SHOWN_LINES} picked={picked} onPick={(index) => setPicked(index === picked ? null : index)} /> : null}
        {line ? <LineComment key={picked} bot={bot} thread={thread} path={file.path} line={line} done={() => setPicked(null)} /> : null}
      </VStack>
    </Disclosure>
  )
}

function LineComment({ bot, thread, path, line, done }: { bot: Bot; thread?: WorkTask; path: string; line: ChangedLine; done: () => void }) {
  const tr = useTr()
  const store = useStore()
  const [comment, setComment] = useState('')
  const send = () => {
    if (!comment.trim()) return
    const text = commentMessage(path, line, comment)
    if (thread?.thread) store.sendToThread({ botId: bot.id, taskId: thread.id }, thread.thread, text)
    else store.send(text, bot.id)
    analytics.track({ event: 'diff_comment_sent', thread: !!thread?.thread })
    done()
  }
  return (
    <HStack gap={6} align="flex-end" className="changes-comment fade-in">
      <textarea
        className="changes-comment-field"
        autoFocus
        rows={2}
        value={comment}
        aria-label={tr('Comment on this line')}
        placeholder={`${tr('Comment on this line')} (${line.number})`}
        onChange={(e) => setComment(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation()
            done()
          } else if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            send()
          }
        }}
      />
      <IconButton title="Send" icon="paperplane" size={26} disabled={!comment.trim()} onClick={send} />
    </HStack>
  )
}
