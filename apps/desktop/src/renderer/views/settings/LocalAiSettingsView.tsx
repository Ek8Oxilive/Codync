import { useCallback, useEffect, useState } from 'react'
import { Button, CardForm, CardSection, Spinner, ValueRow } from '../../components/Controls'
import { Text } from '../../components/Text'
import { VStack } from '../../components/Stack'
import { useTr } from '../../lib/use-language'
import { useStore } from '../../store/context'
import { errorText, liveClient } from './parts'
import * as ai from './local-ai'

/**
 * Local AI: the servers the computer finds for the agent "Local AI" (Ollama, LM Studio, llama.cpp…), and one server
 * of the user's own (an OpenAI-compatible address, a key when it wants one). The computer is the store in `StoreContext`.
 */
export function LocalAiSettingsView() {
  const tr = useTr()
  const store = useStore()
  const client = liveClient(store)
  const [status, setStatus] = useState<ai.LocalAiStatus | null>(null)
  const [error, setError] = useState<string | null>(null)
  const refresh = useCallback(async () => {
    if (!client) return
    setError(null)
    try {
      setStatus(await ai.localAi(client))
    } catch (e) {
      setError(errorText(e))
    }
  }, [client])
  useEffect(() => void refresh(), [refresh])

  const found = status?.servers ?? []
  return (
    <CardForm>
      <CardSection
        title="Servers on this computer"
        footer="Pick the agent Local AI for a bot, then one of these models. Everything stays on this computer."
        accessory={<Button kind="secondary" onClick={() => void refresh()} disabled={!client}>Refresh</Button>}
      >
        {!status && !error
          ? [<ValueRow key="wait" label="Looking for servers"><Spinner /></ValueRow>]
          : found.length === 0
            ? [<ValueRow key="none" label="No server answers" detail="Start Ollama, LM Studio or llama.cpp's llama-server, or add your own below." />]
            : found.map((s) => <ValueRow key={s.id} label={s.name} detail={`${s.url} · ${tr(ai.modelsSummary(s.models))}`}>{tr('{count} models').replace('{count}', String(s.models.length))}</ValueRow>)}
      </CardSection>
      {error ? <Text tone="secondary">{error}</Text> : null}
      {client ? <OwnServer saved={status?.saved ?? null} done={refresh} /> : null}
    </CardForm>
  )
}

/** The user's own server: tried first, kept when it answers with its models. */
function OwnServer({ saved, done }: { saved: ai.LocalAiStatus['saved']; done: () => Promise<void> }) {
  const tr = useTr()
  const client = liveClient(useStore())!
  const [url, setUrl] = useState(saved?.url ?? '')
  const [key, setKey] = useState('')
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<{ ok: boolean; text: string } | null>(null)
  useEffect(() => setUrl(saved?.url ?? ''), [saved?.url])
  const run = async (work: () => Promise<string>) => {
    setBusy(true)
    setResult(null)
    try {
      setResult({ ok: true, text: await work() })
    } catch (e) {
      setResult({ ok: false, text: errorText(e) })
    } finally {
      setBusy(false)
    }
  }
  const save = () =>
    run(async () => {
      const tried = await ai.tryLocalAi(client, url, key)
      await ai.saveLocalAi(client, url.trim(), key.trim())
      setKey('')
      await done()
      return tr('Saved. {count} models found.').replace('{count}', String(tried.servers[0]?.models.length ?? 0))
    })
  const remove = () =>
    run(async () => {
      await ai.saveLocalAi(client, '', '')
      setUrl('')
      setKey('')
      await done()
      return tr('Removed.')
    })
  return (
    <CardSection title="Your own server" footer="Any OpenAI-compatible server: vLLM, LocalAI, a GPU machine on your network. The address ends in /v1 or not; the key is kept by the computer, never shown again.">
      {[
        <div key="url" className="settings-row">
          <Text tone="text">{tr('Address')}</Text>
          <input className="settings-field" aria-label={tr('Address')} placeholder="http://127.0.0.1:8000/v1" value={url} spellCheck={false} onChange={(e) => setUrl(e.target.value)} />
        </div>,
        <div key="key" className="settings-row">
          <Text tone="text">{tr('Key')}</Text>
          <input className="settings-field" aria-label={tr('Key')} type="password" autoComplete="off" placeholder={saved?.hasKey ? tr('Saved. Type to replace it') : tr('Optional')} value={key} onChange={(e) => setKey(e.target.value)} />
        </div>,
        <VStack key="actions" gap={8} className="settings-row">
          <Button onClick={() => void save()} disabled={busy || !url.trim()}>Check and save</Button>
          {saved ? <Button kind="destructive" onClick={() => void remove()} disabled={busy}>Remove</Button> : null}
          {result ? <Text tone="secondary">{result.text}</Text> : null}
        </VStack>,
      ]}
    </CardSection>
  )
}
