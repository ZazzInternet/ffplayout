import dayjs from 'dayjs'
import timezone from 'dayjs/plugin/timezone.js'
import utc from 'dayjs/plugin/utc.js'

dayjs.extend(timezone)
dayjs.extend(utc)

const INPUT_FORMAT = 'YYYY-MM-DDTHH:mm'

/**
 * Times as the channel sees them. Schedules are planned in the timezone of
 * the channel, which can differ from the one of the browser.
 */
export function channelTime(zone: () => string, locale: () => string) {
    /** Value of a `datetime-local` input for an RFC 3339 time. */
    function toInput(time: string | null | undefined): string {
        return time ? dayjs(time).tz(zone()).format(INPUT_FORMAT) : ''
    }

    /** RFC 3339 time in UTC for the value of a `datetime-local` input. */
    function fromInput(value: string): string | null {
        if (!value) return null

        const time = dayjs.tz(value, INPUT_FORMAT, zone())

        return time.isValid() ? time.utc().format('YYYY-MM-DDTHH:mm:ss[Z]') : null
    }

    function formatter(options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
        try {
            return new Intl.DateTimeFormat(locale(), { ...options, timeZone: zone() })
        } catch {
            // An unknown locale or timezone must not break a list of times.
            return new Intl.DateTimeFormat(undefined, options)
        }
    }

    /** Date and time of an RFC 3339 time, or of milliseconds since the Unix epoch. */
    function format(time: string | number | null | undefined): string {
        if (time === null || time === undefined || time === '') return ''

        return formatter({ dateStyle: 'short', timeStyle: 'short' }).format(new Date(time))
    }

    /** A range without repeating the date when both ends are on the same day. */
    function formatRange(from: string, until: string): string {
        const sameDay = dayjs(from).tz(zone()).isSame(dayjs(until).tz(zone()), 'day')
        const end = sameDay ? formatter({ timeStyle: 'short' }).format(new Date(until)) : format(until)

        return `${format(from)} – ${end}`
    }

    return { toInput, fromInput, format, formatRange }
}

/** The current wall-clock time of a channel, written as `YYYY-MM-DDTHH:mm:ss`. */
export function channelWallClock(zone: string): string {
    try {
        return dayjs().tz(zone).format('YYYY-MM-DDTHH:mm:ss')
    } catch {
        // An unknown timezone must not break the calendar.
        return dayjs().utc().format('YYYY-MM-DDTHH:mm:ss')
    }
}
