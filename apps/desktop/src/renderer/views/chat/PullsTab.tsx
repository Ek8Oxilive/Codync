import { useState } from 'react'
import { pullCommentMessage, pullLink, pullState, type PullDetail, type PullRemark, type Pulls, type PullsStatus, type PullSummary } from '@shared/project-views'
import type { Bot } from '@shared/models'
import type { WorkTask } from '@shared/work'
import { ChoicePicker, IconButton, Spinner } from '../../components/Controls'
import { HStack, VStack } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useTr } from '../../lib/use-language'
import { useScreenViewed } from '../../store/analytics'
import { DiffFile, Quiet } from './DiffFile'
import { useHostRead } from './use-host-read'
import './project-views.css'

const WHY: Record<Exclude<PullsStatus, 'ok'>, string> = {
  noRepository: 'This folder is not in a git repository.',
  noGithub: 'This repository has no remote on GitHub.',
  noGh: 'Install the GitHub CLI (gh) on the computer to see pull requests.',
  signedOut: 'Sign in on the computer with gh auth login to see pull requests.',
}

/**
 * The pull requests of the repository the bot works in, or `thread`'s: the branch's first, then the open ones; one
 * opens on what it says and changes. Read only: nothing goes to GitHub. A click on a line writes a comment about it,
 * sent to the bot as a message.
 */
export function PullsTab({ bot, thread }: { bot: Bot; thread?: WorkTask }) {
  const tr = useTr()
  const at = thread?.thread ?? bot.id
  const [remote, setRemote] = useState<string | null>(null)
  const [number, setNumber] = useState<number | null>(null)
  const { answer, loading, error, reload } = useHostRead<Pulls>('botPullRequests', remote ? { botId: at, remote } : { botId: at })
  useScreenViewed('bot_pulls')
  if (number !== null && answer?.remote) {
    return <Pull key={number} bot={bot} thread={thread} remote={answer.remote} number={number} back={() => setNumber(null)} />
  }
  return (
    <VStack gap={10} className="changes-tab">
      <HStack gap={8}>
        {answer && answer.repos.length > 1 && answer.remote
          ? <ChoicePicker selection={answer.remote} onChange={setRemote} fits options={answer.repos.map((r) => ({ id: r.remote, label: r.name }))} />
          : <Text size="caption" tone="tertiary" mono truncate>{answer?.repos[0]?.name ?? ''}</Text>}
        <span className="changes-space" />
        {loading ? <Spinner size={12} /> : <IconButton title="Refresh" icon="arrow.clockwise" size={24} onClick={reload} />}
      </HStack>
      {error ? <Text size="caption" tone="danger" lines={3}>{error}</Text>
        : !answer ? null
        : answer.status !== 'ok' ? <Quiet text={tr(WHY[answer.status])} />
        : answer.pulls.length === 0 ? <Quiet text={tr('No open pull requests.')} />
        : <VStack className="outlined-card">{answer.pulls.map((pull) => <Row key={pull.number} pull={pull} open={() => setNumber(pull.number)} />)}</VStack>}
      {answer?.truncated ? <Quiet text={tr('Only the newest pull requests are listed.')} /> : null}
    </VStack>
  )
}

function Row({ pull, open }: { pull: PullSummary; open: () => void }) {
  const tr = useTr()
  return (
    <button className="project-row pull-row press" onClick={open}>
      <VStack as="span" gap={2} grow>
        <Text size="body" tone="text" lines={2}>{pull.title}</Text>
        <Text size="caption" tone="tertiary" truncate>
          {[`#${pull.number}`, tr(pullState(pull)), pull.author?.login, pull.current ? tr('This branch') : null].filter(Boolean).join(' · ')}
        </Text>
      </VStack>
    </button>
  )
}

function Pull({ bot, thread, remote, number, back }: { bot: Bot; thread?: WorkTask; remote: string; number: number; back: () => void }) {
  const tr = useTr()
  const { answer: pull, loading, error, reload } = useHostRead<PullDetail>('botPullRequest', { botId: thread?.thread ?? bot.id, remote, number })
  const link = pull ? pullLink(pull.url) : null
  // The newest last, as on GitHub; a review that only says its verdict still says it.
  const remarks = pull ? [...pull.reviews.filter((r) => r.body || r.state !== 'COMMENTED'), ...pull.comments] : []
  return (
    <VStack gap={10} className="changes-tab fade-in">
      <HStack gap={8}>
        <IconButton title="Back" icon="chevron.left" size={24} onClick={back} />
        <Text size="caption" tone="tertiary" mono truncate grow>{pull ? `#${number} · ${pull.baseRefName} ← ${pull.headRefName}` : `#${number}`}</Text>
        {link ? <IconButton title="Open on GitHub" icon="arrow.up.right.square" size={24} onClick={() => window.codync.app.openExternal(link)} /> : null}
        {loading ? <Spinner size={12} /> : <IconButton title="Refresh" icon="arrow.clockwise" size={24} onClick={reload} />}
      </HStack>
      {error ? <Text size="caption" tone="danger" lines={3}>{error}</Text> : null}
      {pull ? <>
        <Text as="div" size="body" weight="semibold" tone="text">{pull.title}</Text>
        <Text size="caption" tone="tertiary">{[tr(pullState(pull)), pull.author?.login, `+${pull.additions} −${pull.deletions}`].filter(Boolean).join(' · ')}</Text>
        {/* Written by anyone on GitHub: shown as plain text, nothing in it is drawn or opened. */}
        {pull.body ? <Text as="div" size="caption" tone="secondary" className="pull-text">{pull.body}</Text> : null}
        {remarks.map((remark, i) => <Remark key={i} remark={remark} />)}
        {pull.diffError ? <Text size="caption" tone="danger" lines={3}>{pull.diffError}</Text> : null}
        {pull.files.map((file, i) => <DiffFile key={`${i}/${file.path}`} bot={bot} thread={thread} file={file} message={(path, line, comment) => pullCommentMessage(number, path, line, comment)} />)}
        {pull.truncated ? <Quiet text={tr('Some changes are too large to show here.')} /> : null}
      </> : null}
    </VStack>
  )
}

function Remark({ remark }: { remark: PullRemark }) {
  const tr = useTr()
  const verdict = remark.state === 'APPROVED' ? tr('Approved') : remark.state === 'CHANGES_REQUESTED' ? tr('Changes requested') : null
  return (
    <VStack gap={2} className="pull-remark">
      <Text size="caption" weight="semibold" tone="secondary">{[remark.author?.login, verdict].filter(Boolean).join(' · ')}</Text>
      {remark.body ? <Text as="div" size="caption" tone="secondary" className="pull-text">{remark.body}</Text> : null}
    </VStack>
  )
}
