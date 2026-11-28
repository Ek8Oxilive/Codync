import { useCallback, useEffect, useState } from 'react'
import { useStore } from '../../store/context'

export interface HostReading<T> {
  /** The last answer to this question; null until the first one. */
  answer: T | null
  loading: boolean
  error: string | null
  reload: () => void
}

/** What the host method `method` answers to `params`, asked again when they change, on `reload` and when `again` does. */
export function useHostRead<T>(method: string, params: Record<string, unknown>, again?: unknown): HostReading<T> {
  const client = useStore().client
  const key = JSON.stringify([method, params])
  const [read, setRead] = useState<{ key: string; answer: T | null; error: string | null } | null>(null)
  const [loading, setLoading] = useState(false)
  const [turn, setTurn] = useState(0)
  useEffect(() => {
    if (!client) return
    let left = false
    setLoading(true)
    client.call<T>(method, params).then(
      (answer) => ({ key, answer, error: null }),
      (error: unknown) => ({ key, answer: null, error: error instanceof Error ? error.message : String(error) }),
    ).then((next) => {
      if (left) return
      setRead(next)
      setLoading(false)
    })
    return () => {
      left = true
    }
    // `key` stands for `method` and `params`.
  }, [client, key, again, turn])
  const current = read?.key === key ? read : null
  const reload = useCallback(() => setTurn((n) => n + 1), [])
  return { answer: current?.answer ?? null, loading, error: current?.error ?? null, reload }
}
