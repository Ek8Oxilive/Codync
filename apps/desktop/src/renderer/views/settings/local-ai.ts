import type { HostClient } from '../../client/host-client'

// Local AI (host/src/agent/local_ai.rs): the servers on this computer the agent "Local AI" talks to. The computer
// finds Ollama, LM Studio, llama.cpp and the like by itself; one server of the user's own is kept as the agent's
// saved variables, so its key never comes back here.

/** The agent bots pick for these servers. */
export const LOCAL_AI_AGENT = 'local'
/** The saved variables holding the user's own server (names the host reads). */
export const ENV_URL = 'LOCAL_AI_URL'
export const ENV_KEY = 'LOCAL_AI_API_KEY'

export interface LocalAiServer {
  id: string
  name: string
  url: string
  models: string[]
  /** The user's own server, not one of the usual ones. */
  custom: boolean
  hasKey: boolean
}

export interface LocalAiStatus {
  servers: LocalAiServer[]
  /** The user's own server as saved; null while none is. Never its key. */
  saved: { url: string; hasKey: boolean } | null
}

/** The servers answering now. */
export const localAi = (c: HostClient) => c.call<LocalAiStatus>('localAi', {}, 15_000)

/** Tries an address (and key) before it is kept: the models it lists, or why it can't be used. */
export const tryLocalAi = (c: HostClient, url: string, key: string) => c.call<LocalAiStatus>('localAi', { url, key }, 15_000)

/** Keeps the user's own server (an empty address removes it); the key stays on the computer. */
export const saveLocalAi = (c: HostClient, url: string, key: string) =>
  c.call('setAgentEnv', { backend: LOCAL_AI_AGENT, vars: { [ENV_URL]: url, [ENV_KEY]: url ? key : '' } }, 60_000)

/** What a server line says of its models: the count, and the first names. */
export function modelsSummary(models: string[], shown = 3): string {
  if (models.length === 0) return 'No model loaded'
  const head = models.slice(0, shown).join(', ')
  return models.length > shown ? `${head} +${models.length - shown}` : head
}
