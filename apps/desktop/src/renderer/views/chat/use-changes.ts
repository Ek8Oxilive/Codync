import { useCallback, useEffect, useState } from 'react'
import type { Changes, ChangesScope } from '@shared/changes'
import { useStore } from '../../store/context'

export interface ChangesReading {
  /** The last answer for this bot and scope; null until the first one. */
  changes: Changes | null
  loading: boolean
  error: string | null
  reload: () => void
}

/** The changes of the folder `botId` works in, read again on `reload` and each time the bot starts or stops working. */
export function useChanges(botId: string, scope: ChangesScope, working: boolean): ChangesReading {
  const client = useStore().client
  const key = `${botId}/${scope}`
  const [answer, setAnswer] = useState<{ key: string; changes: Changes | null; error: string | null } | null>(null)
  const [loading, setLoading] = useState(false)
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    if (!client) return
    let left = false
    setLoading(true)
    client.call<Changes>('botChanges', { botId, scope }).then(
      (changes) => ({ key, changes, error: null }),
      (error: unknown) => ({ key, changes: null, error: error instanceof Error ? error.message : String(error) }),
    ).then((next) => {
      if (left) return
      setAnswer(next)
      setLoading(false)
    })
    return () => {
      left = true
    }
  }, [client, botId, scope, key, working, turn])
  const current = answer?.key === key ? answer : null
  const reload = useCallback(() => setTurn((n) => n + 1), [])
  return { changes: current?.changes ?? null, loading, error: current?.error ?? null, reload }
}
