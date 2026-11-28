/** What a key press says, as far as the panel's chooser reads it. */
export interface KeyPress {
  key: string
  metaKey: boolean
  ctrlKey: boolean
  altKey: boolean
  repeat: boolean
  isComposing: boolean
  defaultPrevented: boolean
}

/** The view among `choices` a press opens: its letter alone (either case), not a shortcut, a held key, an input
 * method's keystroke or a press something else already answered. */
export function chooserKey<T extends { key?: string }>(press: KeyPress, choices: readonly T[]): T | undefined {
  if (press.defaultPrevented || press.repeat || press.isComposing || press.metaKey || press.ctrlKey || press.altKey) return undefined
  const key = press.key.toLowerCase()
  return choices.find((v) => v.key === key)
}

/** The pane that answers among those showing their chooser: the one holding the focus, else the first. */
export const chooserOwner = <T>(choosers: readonly T[], focused: T | null): T | undefined =>
  focused !== null && choosers.includes(focused) ? focused : choosers[0]
