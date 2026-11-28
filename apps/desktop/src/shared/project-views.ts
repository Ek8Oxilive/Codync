// A bot's repository's pull requests (`botPullRequests`, `botPullRequest`) and its project's scripts (`botScripts`,
// `botScriptStart`) as the host reads them, and what their tabs derive from them. Both are for this computer only.
import { commentMessage, hasChanges, type ChangedLine, type FileChange } from './changes.ts'

/** Whether the tabs are offered: a host that reads them (this fork's, as for Changes), reached from its own computer
 * (loopback, an SSH tunnel included): the host refuses other devices. */
export const hasProjectViews = (hostVersion: string | undefined, loopback: boolean) => loopback && hasChanges(hostVersion)

export type PullsStatus = 'ok' | 'noRepository' | 'noGithub' | 'noGh' | 'signedOut'

export interface PullSummary {
  number: number
  title: string
  author: { login: string } | null
  state: string
  isDraft: boolean
  headRefName: string
  baseRefName: string
  updatedAt: string
  url: string
  /** The pull request of the branch checked out in the bot's folder. */
  current: boolean
}

export interface Pulls {
  status: PullsStatus
  repos: { remote: string; name: string }[]
  remote: string | null
  branch: string | null
  pulls: PullSummary[]
  truncated: boolean
}

/** A comment, or a review with its verdict (`state`). */
export interface PullRemark {
  author: { login: string } | null
  body: string
  state: string
}

export interface PullDetail extends Omit<PullSummary, 'current'> {
  body: string
  additions: number
  deletions: number
  comments: PullRemark[]
  reviews: PullRemark[]
  files: FileChange[]
  truncated: boolean
  diffError: string | null
}

/** How a pull request stands, as a phrase of its own: `Open` is already the verb of a button. */
export function pullState(pull: Pick<PullSummary, 'state' | 'isDraft'>): 'Draft' | 'Still open' | 'Merged' | 'Closed' {
  if (pull.state === 'MERGED') return 'Merged'
  if (pull.state === 'CLOSED') return 'Closed'
  return pull.isDraft ? 'Draft' : 'Still open'
}

/** The link to open for a pull request: only a page of github.com. */
export const pullLink = (url: string) => (url.startsWith('https://github.com/') ? url : null)

/** A comment on a line of a pull request's diff, as the bot gets it: which pull request, then as for its changes. */
export const pullCommentMessage = (number: number, path: string, line: ChangedLine, comment: string) =>
  `Pull request #${number}\n${commentMessage(path, line, comment)}`

export interface Script {
  kind: string
  /** Relative to the bot's folder; empty for the folder itself. */
  folder: string
  name: string
  body: string
  digest: string
  command: string
  /** What a terminal opened in the bot's folder is given to run it. */
  line: string
}

export interface Scripts {
  scripts: Script[]
  truncated: boolean
}

/** The scripts by folder, in the order listed. */
export function scriptGroups(scripts: readonly Script[]): { folder: string; scripts: Script[] }[] {
  const groups = new Map<string, Script[]>()
  for (const script of scripts) groups.set(script.folder, [...(groups.get(script.folder) ?? []), script])
  return [...groups].map(([folder, scripts]) => ({ folder, scripts }))
}

export const scriptKey = (s: Pick<Script, 'kind' | 'folder' | 'name'>) => `${s.kind}\0${s.folder}\0${s.name}`

/** `shown` as a newer reading of the list has it, only if it still reads the same: what may run. */
export const unchanged = (shown: Script, now: readonly Script[]): Script | undefined =>
  now.find((s) => scriptKey(s) === scriptKey(shown) && s.digest === shown.digest)
