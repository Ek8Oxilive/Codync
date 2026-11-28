import { useState } from 'react'
import { numberedLines, type ChangedLine, type FileChange } from '@shared/changes'
import type { Bot } from '@shared/models'
import type { WorkTask } from '@shared/work'
import { Disclosure, IconButton } from '../../components/Controls'
import { HStack, VStack } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { analytics } from '../../store/analytics'
import { useStore } from '../../store/context'
import { DiffView } from './PermissionCard'
import './changes-tab.css'

/** A diff longer than this shows its first lines only: the page stays quick. */
const SHOWN_LINES = 1000

/** The message a comment on a line of a file is sent to the bot as. */
export type LineMessage = (path: string, line: ChangedLine, comment: string) => string

export function Quiet({ text }: { text: string }) {
  return <Text as="div" size="body" tone="secondary" className="changes-quiet">{text}</Text>
}

/**
 * One file of a diff, folded to its path and counts until opened; then its lines, and a comment on the one picked,
 * sent to the bot (into `thread`, beside one) as `message` words it.
 */
export function DiffFile({ bot, thread, file, message }: { bot: Bot; thread?: WorkTask; file: FileChange; message: LineMessage }) {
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
        {line ? <LineComment key={picked} bot={bot} thread={thread} line={line} text={(comment) => message(file.path, line, comment)} done={() => setPicked(null)} /> : null}
      </VStack>
    </Disclosure>
  )
}

function LineComment({ bot, thread, line, text, done }: { bot: Bot; thread?: WorkTask; line: ChangedLine; text: (comment: string) => string; done: () => void }) {
  const tr = useTr()
  const store = useStore()
  const [comment, setComment] = useState('')
  const send = () => {
    if (!comment.trim()) return
    if (thread?.thread) store.sendToThread({ botId: bot.id, taskId: thread.id }, thread.thread, text(comment))
    else store.send(text(comment), bot.id)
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
