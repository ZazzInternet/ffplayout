/** Pure helpers for the clip graphics timeline; validation stays in playlistGraphics.ts. */
import type { GraphicEvent } from './playlistGraphics.ts'

export interface GraphicSpan {
    start: number
    /** End of the first presentation, clamped to the clip. */
    end: number
    fadeIn: number
    fadeOut: number
    /** No explicit duration: the graphic stays until the source or the clip ends. */
    open: boolean
    /** Later fade cycles inside the clip, as [start, end] pairs. */
    repeats: [number, number][]
}

const finite = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value)

/** Round to the timeline grid without binary noise (0.1 + 0.2 → 0.3). */
export function snapTime(value: number, step = 0.1): number {
    if (!finite(value) || !(step > 0)) return 0
    return Math.round(Math.round(value / step) * step * 1e6) / 1e6
}

/** Total presentation length a Take asks for, if it is finite. */
export function graphicEventDuration(event: GraphicEvent): number | undefined {
    if (finite(event.duration)) return event.duration
    if (finite(event.hold)) return (event.fade_in ?? 0) + event.hold + (event.fade_out ?? 0)
    return undefined
}

/** Where a Take is on screen within the clip, mirroring how the engine shortens fades. */
export function graphicSpan(event: GraphicEvent, clipDuration: number): GraphicSpan | undefined {
    if (event.action !== 'take' || !finite(event.at) || !finite(clipDuration) || clipDuration <= 0) return undefined
    const start = Math.max(0, event.at)
    if (start >= clipDuration) return undefined
    const requested = graphicEventDuration(event)
    const length = Math.max(0, Math.min(requested ?? Infinity, clipDuration - start))
    let fadeIn = Math.max(0, finite(event.fade_in) ? event.fade_in : 0)
    let fadeOut = Math.max(0, finite(event.fade_out) ? event.fade_out : 0)
    if (fadeIn + fadeOut > length) {
        fadeIn = (length * fadeIn) / (fadeIn + fadeOut)
        fadeOut = length - fadeIn
    }
    const repeats: [number, number][] = []
    const count = event.repeat ?? 1
    const cycle = length + Math.max(0, finite(event.pause) ? event.pause : 0)
    if (requested !== undefined && count !== 1 && length > 0 && cycle > 0) {
        const total = count === 'forever' ? Infinity : finite(count) ? count : 1
        // The cap only limits drawing; very short cycles would otherwise create thousands of bars.
        for (let n = 1; n < total && n <= 200; n++) {
            const from = start + cycle * n
            if (from >= clipDuration) break
            repeats.push([from, Math.min(clipDuration, from + length)])
        }
    }
    return { start, end: start + length, fadeIn, fadeOut, open: requested === undefined, repeats }
}

/**
 * Change an action's time and keep the list ordered by time, as validation requires. The action
 * only passes neighbours with a strictly different time, so the listed order of equal times
 * (for example Clear before Take) is preserved.
 */
export function moveGraphicEvent(
    events: readonly GraphicEvent[],
    index: number,
    at: number,
): { events: GraphicEvent[]; index: number } {
    const next = events.slice()
    if (!next[index] || !finite(at)) return { events: next, index }
    const moved = { ...next[index], at: Math.max(0, at) }
    next.splice(index, 1)
    let target = index
    while (target > 0 && next[target - 1].at > moved.at) target--
    while (target < next.length && next[target].at < moved.at) target++
    next.splice(target, 0, moved)
    return { events: next, index: target }
}

/** Set an explicit total duration (replacing the legacy `hold`). */
export function resizeGraphicEvent(events: readonly GraphicEvent[], index: number, duration: number): GraphicEvent[] {
    const next = events.slice()
    if (!next[index] || !finite(duration)) return next
    const resized = { ...next[index], duration: Math.max(0, duration) }
    delete resized.hold
    next[index] = resized
    return next
}

/** The Take that put a layer on screen before the given action, if any. */
export function graphicLayerSource(events: readonly GraphicEvent[], index: number): GraphicEvent | undefined {
    const layer = events[index]?.layer
    if (layer === undefined) return undefined
    for (let i = index - 1; i >= 0; i--) {
        const event = events[i]
        if (event.action === 'clear_all') return undefined
        if (event.layer !== layer) continue
        if (event.action === 'take') return event
        if (event.action === 'clear') return undefined
    }
    return undefined
}

/** Evenly spaced axis labels (at most five) for a clip length. */
export function timelineTicks(duration: number): number[] {
    if (!finite(duration) || duration <= 0) return []
    return [0, 0.25, 0.5, 0.75, 1].map((part) => Math.round(duration * part * 100) / 100)
}
