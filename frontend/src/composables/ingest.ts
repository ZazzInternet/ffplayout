import type { LiveInput } from '@/types/playout_config'

export const INGEST_SOURCE_SCHEME = 'ingest://'

/** Seconds a live input plays when it has no end time; editable in the playlist. */
export const DEFAULT_INGEST_DURATION = 3600

/** Shortest slot a live input gets from its validity window. */
const MIN_INGEST_DURATION = 60

/** Minutes an operator can add to a running transmission with one click. */
export const INGEST_EXTENSIONS = [5, 15, 30]

/** Where a live input stands in its validity window. */
export type IngestState = 'disabled' | 'scheduled' | 'open' | 'expired'

export function isIngestSource(source: string | undefined | null): boolean {
    return (source ?? '').toLowerCase().startsWith(INGEST_SOURCE_SCHEME)
}

/** Returns the live input id of an `ingest://<id>` playlist source. */
export function ingestId(source: string | undefined | null): number | undefined {
    if (!isIngestSource(source)) return undefined

    const id = (source ?? '').slice(INGEST_SOURCE_SCHEME.length).replace(/\/+$/, '')

    return /^[1-9]\d*$/.test(id) ? Number(id) : undefined
}

export function ingestSource(id: number): string {
    return `${INGEST_SOURCE_SCHEME}${id}`
}

export function newIngest(): LiveInput {
    return {
        id: 0,
        name: '',
        enabled: true,
        // A new live input plays where the playlist puts it.
        auto_takeover: false,
        priority: 0,
        idle_timeout_ms: 2000,
        backend: 'rtmp',
        identifier: '',
        options: {},
        demuxer_options: {},
        valid_from: null,
        valid_until: null,
    }
}

export function ingestLabel(input: Pick<LiveInput, 'id' | 'name' | 'backend'>): string {
    return input.name.trim() || `${input.backend.toUpperCase()} #${input.id}`
}

export function ingestState(input: LiveInput, now: number = Date.now()): IngestState {
    if (!input.enabled) return 'disabled'
    if (input.valid_until && now >= Date.parse(input.valid_until)) return 'expired'
    if (input.valid_from && now < Date.parse(input.valid_from)) return 'scheduled'

    return 'open'
}

/** Length of the playlist slot a live input gets when it is added. */
export function ingestDuration(input: LiveInput): number {
    if (!input.valid_from || !input.valid_until) return DEFAULT_INGEST_DURATION

    const seconds = Math.round((Date.parse(input.valid_until) - Date.parse(input.valid_from)) / 1000)

    return Number.isFinite(seconds) ? Math.max(seconds, MIN_INGEST_DURATION) : DEFAULT_INGEST_DURATION
}

/** A listener on one of these hosts accepts publishers on every address of the server. */
const WILDCARD_HOSTS = new Set(['0.0.0.0', '[::]', '::'])

/**
 * The address a publisher sends to. A listener is stored with the address it
 * binds; one that binds all addresses is reached through the host of the panel.
 */
export function publishUrl(input: Pick<LiveInput, 'backend' | 'identifier' | 'options'>, panelHost: string): string {
    const match = /^([a-z]+):\/\/(\[[^\]]*\]|[^/:?#]*)(.*)$/i.exec(input.identifier)

    if (!match) return input.identifier

    const [, scheme, bindHost = '', rest = ''] = match
    const host = WILDCARD_HOSTS.has(bindHost) && panelHost ? panelHost : bindHost
    const url = `${scheme}://${host}${rest}`
    const passphrase = input.backend === 'srt' ? input.options?.passphrase : undefined

    return passphrase ? `${url}?passphrase=${encodeURIComponent(passphrase)}` : url
}

/** A playlist entry that shows the live input for `duration` seconds. */
export function ingestPlaylistItem(input: LiveInput, duration: number, uid: string): PlaylistItem {
    return {
        uid,
        begin: 0,
        title: ingestLabel(input),
        source: ingestSource(input.id),
        in: 0,
        out: duration,
        duration,
        ad: false,
    }
}

/** Options as editable text, one `name=value` per line. */
export function optionsToText(options: Record<string, string>): string {
    return Object.entries(options)
        .map(([name, value]) => `${name}=${value}`)
        .join('\n')
}

/** Parses `name=value` lines; lines without a name or a value are dropped. */
export function textToOptions(text: string): Record<string, string> {
    const options: Record<string, string> = {}

    for (const line of text.split('\n')) {
        const separator = line.indexOf('=')
        const name = separator < 0 ? '' : line.slice(0, separator).trim()
        const value = separator < 0 ? '' : line.slice(separator + 1).trim()

        if (name && value) options[name] = value
    }

    return options
}
