// The changes of a bot's folder as the host reads them (`botChanges`), and what the Changes tab derives from them.
import { isBelow } from './compat.ts'
import type { FileDiff } from './models.ts'

export type ChangesScope = 'uncommitted' | 'branch'

export interface FileChange extends FileDiff {
  binary: boolean
  /** Its patch was cut, or left out, to keep the answer small. */
  truncated: boolean
}

export interface Changes {
  /** False when the folder isn't in a git repository. */
  repo: boolean
  branch: string | null
  /** What a branch's changes are counted from; null when there is no default branch to compare with. */
  base: string | null
  files: FileChange[]
  truncated: boolean
}

/** The first host version this fork reads changes from (`botChanges`). */
export const CHANGES_HOST = '2.54.0'
export const hasChanges = (hostVersion: string | undefined) => !!hostVersion && !isBelow(hostVersion, CHANGES_HOST)

/** A changed line a comment can be about: its number in the new file, or in the old one when it was removed. */
export interface ChangedLine {
  number: number
  removed: boolean
  text: string
}

/** Each line of a patch's hunks with its number; null for a hunk's header and git's "no newline" note. */
export function numberedLines(patch: string): (ChangedLine | null)[] {
  let before = 0
  let after = 0
  return patch.replace(/\n$/, '').split('\n').map((line) => {
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line)
    if (hunk) {
      before = Number(hunk[1])
      after = Number(hunk[2])
      return null
    }
    const text = line.slice(1)
    switch (line[0]) {
      case '+': return { number: after++, removed: false, text }
      case '-': return { number: before++, removed: true, text }
      case ' ':
        before++
        return { number: after++, removed: false, text }
      default: return null
    }
  })
}

/** The message a comment on `line` of `path` is sent to the bot as: where it is, the line, then the comment. */
export function commentMessage(path: string, line: ChangedLine, comment: string): string {
  // A fence longer than any run of backticks in the line, so the line can't close it.
  const longest = Math.max(0, ...(line.text.match(/`+/g) ?? []).map((run) => run.length))
  const fence = '`'.repeat(Math.max(3, longest + 1))
  const where = `${path}:${line.number}${line.removed ? ' (−)' : ''}`
  return `${where}\n${fence}\n${line.removed ? '-' : ''}${line.text}\n${fence}\n${comment.trim()}`
}
