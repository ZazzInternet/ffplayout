import dayjs from 'dayjs'
import utc from 'dayjs/plugin/utc.js'

dayjs.extend(utc)

/**
 * The calendar works in wall-clock times of the channel, written without a
 * timezone. Reading them as UTC keeps day arithmetic free of the daylight
 * saving rules of whatever zone the browser is in.
 */
export const WALL_CLOCK = 'YYYY-MM-DDTHH:mm:ss'
export const DAY = 'YYYY-MM-DD'

const DAY_SECONDS = 86400

export function wall(value: string) {
    return dayjs.utc(value)
}

export function addDays(day: string, days: number): string {
    return wall(day).add(days, 'day').format(DAY)
}

/** The first day of the week `day` is in. `firstWeekday`: 0 = Sunday, 1 = Monday. */
export function weekStart(day: string, firstWeekday: number): string {
    const date = wall(day)

    return date.subtract((date.day() - firstWeekday + 7) % 7, 'day').format(DAY)
}

export function weekDays(day: string, firstWeekday: number): string[] {
    const first = weekStart(day, firstWeekday)

    return Array.from({ length: 7 }, (_, index) => addDays(first, index))
}

/** The six weeks a month view shows for the month `day` is in. */
export function monthDays(day: string, firstWeekday: number): string[] {
    const first = weekStart(wall(day).startOf('month').format(DAY), firstWeekday)

    return Array.from({ length: 42 }, (_, index) => addDays(first, index))
}

/** ISO weekday of a day: 1 = Monday to 7 = Sunday, as calendar entries store it. */
export function isoWeekday(day: string): number {
    return wall(day).day() || 7
}

export interface DayBlock {
    segment: TimelineSegment
    /** Position within the day, as fractions of its height. */
    top: number
    height: number
    /** The segment begins, or ends, within this day. */
    startsHere: boolean
    endsHere: boolean
}

/** The parts of `segments` that fall on `day`, positioned within that day. */
export function dayBlocks(segments: readonly TimelineSegment[], day: string): DayBlock[] {
    const dayStart = wall(day).startOf('day')
    const dayEnd = dayStart.add(1, 'day')
    const blocks: DayBlock[] = []

    for (const segment of segments) {
        const start = wall(segment.start)
        const end = wall(segment.end)

        if (!end.isAfter(dayStart) || !start.isBefore(dayEnd)) continue

        const from = Math.max(0, start.diff(dayStart, 'second'))
        const to = Math.min(DAY_SECONDS, end.diff(dayStart, 'second'))

        blocks.push({
            segment,
            top: from / DAY_SECONDS,
            height: (to - from) / DAY_SECONDS,
            startsHere: !start.isBefore(dayStart),
            endsHere: !end.isAfter(dayEnd),
        })
    }

    return blocks
}

/** Scheduled segments that touch `day`, one per calendar entry. */
export function dayEntries(segments: readonly TimelineSegment[], day: string): TimelineSegment[] {
    const seen = new Set<number>()

    return dayBlocks(segments, day)
        .map((block) => block.segment)
        .filter((segment) => {
            if (segment.kind !== 'schedule' || segment.entry_id === null || seen.has(segment.entry_id)) return false

            seen.add(segment.entry_id)

            return true
        })
}

/** The wall-clock time at a fraction of `day`, rounded down to `stepMinutes`. */
export function timeAt(day: string, fraction: number, stepMinutes = 30): string {
    const minutes = Math.floor((Math.min(Math.max(fraction, 0), 0.9999) * 1440) / stepMinutes) * stepMinutes

    return wall(day).startOf('day').add(minutes, 'minute').format(WALL_CLOCK)
}

/** Midnight at the end of the day of a wall-clock time. */
export function endOfDay(time: string): string {
    return wall(time).startOf('day').add(1, 'day').format(WALL_CLOCK)
}

export type EntryState = 'past' | 'current' | 'upcoming'

/**
 * Whether an entry is over, is in one of its time spans, or comes later.
 * A repeating entry is over once its last repetition has ended.
 */
export function entryState(entry: ScheduleEntry, now: string): EntryState {
    const start = wall(entry.start_at)
    const end = wall(entry.end_at)
    const current = wall(now)
    const length = end.diff(start, 'second')

    if (entry.weekdays.length === 0) {
        if (!current.isBefore(end)) return 'past'

        return current.isBefore(start) ? 'upcoming' : 'current'
    }

    if (current.isBefore(start)) return 'upcoming'

    // A repetition that covers `now` started at most its own length ago.
    for (let back = 0; back <= Math.ceil(length / DAY_SECONDS); back++) {
        const day = current.subtract(back, 'day').format(DAY)
        const repeats = entry.weekdays.includes(isoWeekday(day))
        const inRange = day >= start.format(DAY) && (!entry.repeat_until || day <= entry.repeat_until)

        if (!repeats || !inRange) continue

        const from = wall(`${day}T${start.format('HH:mm:ss')}`)

        if (!current.isBefore(from) && current.isBefore(from.add(length, 'second'))) return 'current'
    }

    if (entry.repeat_until && current.format(DAY) > entry.repeat_until) return 'past'

    return 'upcoming'
}

/** Checks a calendar entry before it is sent; returns the key of the problem. */
export function entryProblem(entry: Omit<ScheduleEntry, 'id'>): string | undefined {
    if (!entry.playlist_id) return 'schedule.errorPlaylist'
    if (!wall(entry.start_at).isValid() || !wall(entry.end_at).isValid()) return 'schedule.errorTimes'
    if (!wall(entry.end_at).isAfter(wall(entry.start_at))) return 'schedule.errorOrder'

    if (entry.weekdays.length > 0 && entry.repeat_until && entry.repeat_until < wall(entry.start_at).format(DAY)) {
        return 'schedule.errorRepeatUntil'
    }

    return undefined
}

/** Seconds as `1d 02:30` / `02:30:15`, for lengths of playlists and entries. */
export function formatLength(seconds: number): string {
    const total = Math.max(0, Math.round(seconds))
    const days = Math.floor(total / DAY_SECONDS)
    const pad = (value: number) => String(value).padStart(2, '0')
    const clock = `${pad(Math.floor((total % DAY_SECONDS) / 3600))}:${pad(Math.floor((total % 3600) / 60))}`

    return days > 0 ? `${days}d ${clock}` : `${clock}:${pad(total % 60)}`
}

function wallFormatter(locale: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
    try {
        return new Intl.DateTimeFormat(locale, { ...options, timeZone: 'UTC' })
    } catch {
        // An unknown locale must not break a list of times.
        return new Intl.DateTimeFormat(undefined, { ...options, timeZone: 'UTC' })
    }
}

/** Formats a wall-clock time of the channel in the language of the interface. */
export function formatWall(value: string, locale: string, options: Intl.DateTimeFormatOptions): string {
    const time = wall(value)

    return time.isValid() ? wallFormatter(locale, options).format(time.toDate()) : ''
}

const DAY_TIME: Intl.DateTimeFormatOptions = {
    weekday: 'short',
    day: '2-digit',
    month: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
}

/** A time span, without repeating the day when both ends are on the same one. */
export function formatWallRange(start: string, end: string, locale: string): string {
    const sameDay = wall(start).format(DAY) === wall(end).format(DAY)
    const until = sameDay ? ({ hour: '2-digit', minute: '2-digit' } as const) : DAY_TIME

    return `${formatWall(start, locale, DAY_TIME)} – ${formatWall(end, locale, until)}`
}

/** Name of an ISO weekday (1 = Monday to 7 = Sunday). */
export function weekdayName(weekday: number, locale: string, width: 'short' | 'long' = 'short'): string {
    // 2024-01-01 was a Monday.
    return formatWall(`2024-01-0${weekday}T12:00:00`, locale, { weekday: width })
}

/**
 * Start of the first time span an entry is on air. A weekly entry starts on
 * the first chosen weekday on or after its start date, which need not be the
 * start date itself. Undefined when the repetition ends before any such day.
 */
export function firstOccurrence(entry: Omit<ScheduleEntry, 'id'>): string | undefined {
    const start = wall(entry.start_at)

    if (!start.isValid()) return undefined
    if (entry.weekdays.length === 0) return entry.start_at

    for (let offset = 0; offset < 7; offset++) {
        const day = start.add(offset, 'day').format(DAY)

        if (entry.repeat_until && day > entry.repeat_until) return undefined
        if (entry.weekdays.includes(isoWeekday(day))) return `${day}T${start.format('HH:mm:ss')}`
    }

    return undefined
}
