import { useEffect, useRef, type RefObject } from 'react'
import { chooserKey, chooserOwner } from '@shared/chooser-keys'
import type { PaneView } from './PanelPane'

/** Where a letter is already someone's: typed text, the remote screen's keyboard, an open menu or list. */
const OWNS_LETTERS = 'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [data-captures-keys], [role="menu"], [role="listbox"]'

/** On screen and reachable: not a closed panel, a page another one covers, or what a modal made inert. */
const live = (pane: Element) => !pane.closest('[inert]') && pane.checkVisibility({ visibilityProperty: true })

/**
 * While the pane `pane` shows its chooser (it carries `data-choosing`), a view's key opens it wherever the focus is,
 * since opening the panel or closing a tab leaves the focus outside it. With two panes choosing, the focused one
 * answers, else the first.
 */
export function useChooserKeys(pane: RefObject<HTMLElement | null>, choosing: boolean, choices: readonly PaneView[], show: (view: string) => void) {
  const latest = useRef({ choices, show })
  latest.current = { choices, show }
  useEffect(() => {
    if (!choosing) return
    const onKey = (e: KeyboardEvent) => {
      const target = e.target instanceof Element ? e.target : null
      const view = chooserKey(e, latest.current.choices)
      if (!view || target?.closest(OWNS_LETTERS)) return
      const choosers = [...document.querySelectorAll('.panel-pane[data-choosing]')].filter(live)
      if (chooserOwner(choosers, target?.closest('.panel-pane') ?? null) !== pane.current) return
      e.preventDefault()
      latest.current.show(view.id)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [pane, choosing])
}
