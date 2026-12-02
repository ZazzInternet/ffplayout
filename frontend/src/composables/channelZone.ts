/**
 * How a channel timezone is told to the operator.
 *
 * Calendar entries, the player clock and the log days follow the timezone of
 * the channel, which can differ from the one of the browser. These helpers
 * turn an IANA name into something readable and say whether the two differ.
 */

/** The timezone of the browser, for example "America/Sao_Paulo". */
export function browserZone(): string {
    try {
        return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'
    } catch {
        return 'UTC'
    }
}

function isUtc(zone: string): boolean {
    return /^(Etc\/)?(UTC|UCT|GMT|Universal|Zulu)$/i.test(zone)
}

/** The place of an IANA name: "America/Sao_Paulo" → "Sao Paulo", "Etc/UTC" → "UTC". */
export function zonePlace(zone: string): string {
    if (!zone || isUtc(zone)) return 'UTC'

    return zone.split('/').pop()?.replace(/_/g, ' ') || zone
}

/** Minutes the zone is ahead of UTC at `at`, or undefined for an unknown zone. */
export function zoneOffsetMinutes(zone: string, at: Date = new Date()): number | undefined {
    try {
        const parts = new Intl.DateTimeFormat('en-US', {
            timeZone: zone || 'UTC',
            hourCycle: 'h23',
            year: 'numeric',
            month: '2-digit',
            day: '2-digit',
            hour: '2-digit',
            minute: '2-digit',
            second: '2-digit',
        }).formatToParts(at)
        const value = (type: string) => Number(parts.find((part) => part.type === type)?.value)
        const local = Date.UTC(
            value('year'),
            value('month') - 1,
            value('day'),
            value('hour'),
            value('minute'),
            value('second'),
        )

        return Math.round((local - Math.floor(at.getTime() / 1000) * 1000) / 60000)
    } catch {
        return undefined
    }
}

/** The offset as "UTC−3", "UTC+5:30" or "UTC". */
export function zoneOffset(zone: string, at: Date = new Date()): string {
    const minutes = zoneOffsetMinutes(zone, at)

    if (minutes === undefined || minutes === 0) return 'UTC'

    const sign = minutes > 0 ? '+' : '−'
    const hours = Math.floor(Math.abs(minutes) / 60)
    const rest = Math.abs(minutes) % 60

    return `UTC${sign}${hours}${rest ? `:${String(rest).padStart(2, '0')}` : ''}`
}

/** "Sao Paulo · UTC−3", or just "UTC". */
export function zoneLabel(zone: string, at: Date = new Date()): string {
    const place = zonePlace(zone)
    const offset = zoneOffset(zone, at)

    return place === offset ? place : `${place} · ${offset}`
}

/** The wall-clock time of the zone at `at`, as "HH:mm". */
export function zoneTime(zone: string, locale: string, at: Date = new Date()): string {
    try {
        return new Intl.DateTimeFormat(locale, {
            timeZone: zone || 'UTC',
            hour: '2-digit',
            minute: '2-digit',
            hourCycle: 'h23',
        }).format(at)
    } catch {
        return ''
    }
}

/** Whether a clock in `zone` shows another time than one in the browser zone. */
export function differsFromBrowser(zone: string, at: Date = new Date(), browser = browserZone()): boolean {
    return zoneOffsetMinutes(zone, at) !== zoneOffsetMinutes(browser, at)
}
