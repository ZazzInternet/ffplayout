import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
    addDays,
    dayBlocks,
    dayEntries,
    endOfDay,
    entryProblem,
    entryState,
    firstOccurrence,
    formatLength,
    isoWeekday,
    monthDays,
    timeAt,
    weekDays,
    weekStart,
} from '../scheduleCalendar.ts'

function segment(start: string, end: string, entry: number | null = 1): TimelineSegment {
    return {
        start,
        end,
        kind: entry === null ? 'default' : 'schedule',
        entry_id: entry,
        playlist_id: 1,
    }
}

function entry(start: string, end: string, weekdays: number[] = [], until: string | null = null): ScheduleEntry {
    return { id: 1, playlist_id: 1, start_at: start, end_at: end, weekdays, repeat_until: until, hard_cut: true }
}

test('weeks start on the chosen weekday', () => {
    // 2026-12-02 is a Wednesday.
    assert.equal(weekStart('2026-12-02', 0), '2026-11-29')
    assert.equal(weekStart('2026-12-02', 1), '2026-11-30')
    assert.equal(weekStart('2026-11-29', 0), '2026-11-29')
    assert.equal(weekStart('2026-11-29', 1), '2026-11-23')
    assert.deepEqual(weekDays('2026-12-02', 1).slice(-2), ['2026-12-05', '2026-12-06'])
    assert.equal(addDays('2026-12-31', 1), '2027-01-01')
    assert.equal(isoWeekday('2026-12-06'), 7)
    assert.equal(isoWeekday('2026-12-07'), 1)
})

test('a month view shows six full weeks around the month', () => {
    const days = monthDays('2026-12-15', 0)

    assert.equal(days.length, 42)
    assert.equal(days[0], '2026-11-29')
    assert.equal(days[41], '2027-01-09')
})

test('segments are cut to the day they are shown in', () => {
    const segments = [
        segment('2026-12-01T22:00:00', '2026-12-02T06:00:00'),
        segment('2026-12-02T06:00:00', '2026-12-02T18:00:00', null),
        segment('2026-12-02T18:00:00', '2026-12-04T00:00:00', 2),
    ]
    const blocks = dayBlocks(segments, '2026-12-02')

    assert.equal(blocks.length, 3)
    assert.deepEqual([blocks[0]!.top, blocks[0]!.height], [0, 0.25])
    assert.deepEqual([blocks[0]!.startsHere, blocks[0]!.endsHere], [false, true])
    assert.deepEqual([blocks[1]!.top, blocks[1]!.height], [0.25, 0.5])
    assert.deepEqual([blocks[2]!.top, blocks[2]!.height], [0.75, 0.25])
    assert.deepEqual([blocks[2]!.startsHere, blocks[2]!.endsHere], [true, false])
    // A segment that ends at midnight does not reach into the next day.
    assert.equal(dayBlocks(segments, '2026-12-04').length, 0)
    assert.deepEqual(
        dayEntries([...segments, segment('2026-12-02T20:00:00', '2026-12-02T21:00:00', 2)], '2026-12-02').map(
            (item) => item.entry_id,
        ),
        [1, 2],
    )
})

test('a click in a day column becomes a time on the half hour', () => {
    assert.equal(timeAt('2026-12-02', 0), '2026-12-02T00:00:00')
    assert.equal(timeAt('2026-12-02', 14.6 / 24), '2026-12-02T14:30:00')
    assert.equal(timeAt('2026-12-02', 1), '2026-12-02T23:30:00')
    assert.equal(endOfDay('2026-12-02T14:30:00'), '2026-12-03T00:00:00')
})

test('an entry is over, current or upcoming', () => {
    const once = entry('2026-12-02T14:00:00', '2026-12-02T17:00:00')

    assert.equal(entryState(once, '2026-12-02T13:59:59'), 'upcoming')
    assert.equal(entryState(once, '2026-12-02T14:00:00'), 'current')
    assert.equal(entryState(once, '2026-12-02T17:00:00'), 'past')

    // Every Saturday from 00:00 for two days, the last time on the 19th.
    const weekend = entry('2026-12-05T00:00:00', '2026-12-07T00:00:00', [6], '2026-12-19')

    assert.equal(entryState(weekend, '2026-12-04T12:00:00'), 'upcoming')
    assert.equal(entryState(weekend, '2026-12-06T12:00:00'), 'current')
    assert.equal(entryState(weekend, '2026-12-09T12:00:00'), 'upcoming')
    assert.equal(entryState(weekend, '2026-12-20T12:00:00'), 'current')
    assert.equal(entryState(weekend, '2026-12-21T12:00:00'), 'past')

    const nightly = entry('2026-12-01T22:00:00', '2026-12-02T02:00:00', [1, 2, 3, 4, 5, 6, 7])

    assert.equal(entryState(nightly, '2026-12-10T01:00:00'), 'current')
    assert.equal(entryState(nightly, '2026-12-10T12:00:00'), 'upcoming')
})

test('an entry is checked before it is stored', () => {
    const valid = entry('2026-12-02T14:00:00', '2026-12-02T17:00:00')

    assert.equal(entryProblem(valid), undefined)
    assert.equal(entryProblem({ ...valid, playlist_id: 0 }), 'schedule.errorPlaylist')
    assert.equal(entryProblem({ ...valid, end_at: '' }), 'schedule.errorTimes')
    assert.equal(entryProblem({ ...valid, end_at: valid.start_at }), 'schedule.errorOrder')
    assert.equal(entryProblem({ ...valid, weekdays: [1], repeat_until: '2026-12-01' }), 'schedule.errorRepeatUntil')
})

test('lengths are written with days when they are long', () => {
    assert.equal(formatLength(0), '00:00:00')
    assert.equal(formatLength(3725.4), '01:02:05')
    assert.equal(formatLength(86400 + 9000), '1d 02:30')
})

test('a weekly entry first airs on its first chosen weekday', () => {
    // 2026-12-02 is a Wednesday.
    assert.equal(firstOccurrence(entry('2026-12-02T14:00:00', '2026-12-02T17:00:00')), '2026-12-02T14:00:00')
    assert.equal(firstOccurrence(entry('2026-12-02T14:00:00', '2026-12-02T17:00:00', [6, 7])), '2026-12-05T14:00:00')
    assert.equal(firstOccurrence(entry('2026-12-02T14:00:00', '2026-12-02T17:00:00', [3])), '2026-12-02T14:00:00')
    // The repetition ends before the first Saturday.
    assert.equal(firstOccurrence(entry('2026-12-02T14:00:00', '2026-12-02T17:00:00', [6], '2026-12-04')), undefined)
})
