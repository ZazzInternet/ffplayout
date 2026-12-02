import { isIngestSource } from './ingest.ts'
import { isWebSource } from './webPages.ts'

/**
 * What a playlist entry plays. The playout treats the kinds differently, so
 * each offers only the settings that have an effect on air.
 */
export type ClipKind = 'file' | 'web' | 'ingest' | 'live'

const LIVE_URL = /^(rtmps?|rtsp|srt|udp|tcp|rist):\/\//i

export function clipKind(source: string | undefined | null): ClipKind {
    if (isWebSource(source)) return 'web'
    if (isIngestSource(source)) return 'ingest'
    if (LIVE_URL.test(source ?? '')) return 'live'

    return 'file'
}

export interface ClipFields {
    /** A start point within the source; live sources start where they are. */
    inPoint: boolean
    /** A separate audio file or URL; web pages and live inputs bring their own. */
    audio: boolean
    /** Graphics over the clip; live inputs are passed through without them. */
    graphics: boolean
    /** Splitting into parts needs a timeline to cut. */
    split: boolean
}

export const CLIP_FIELDS: Record<ClipKind, ClipFields> = {
    file: { inPoint: true, audio: true, graphics: true, split: true },
    web: { inPoint: false, audio: false, graphics: true, split: false },
    ingest: { inPoint: false, audio: false, graphics: false, split: false },
    live: { inPoint: false, audio: true, graphics: true, split: false },
}
