import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
    graphicEventDuration,
    graphicLayerSource,
    graphicSpan,
    moveGraphicEvent,
    resizeGraphicEvent,
    snapTime,
    timelineTicks,
} from '../graphicsTimeline.ts'
import { newGraphicEvent, validateGraphicEvents, type GraphicEvent } from '../playlistGraphics.ts'
import { formatTextPosition, parseTextPosition, textAnchorPlacement, textPlacementFromBox } from '../textPosition.ts'

const take = (at = 0, fields: Partial<GraphicEvent> = {}): GraphicEvent => ({
    ...newGraphicEvent('take', at, 1),
    source: 'graphics/lower-third.png',
    ...fields,
})

test('timeline times snap without binary noise', () => {
    assert.equal(snapTime(0.1 + 0.2), 0.3)
    assert.equal(snapTime(12.34), 12.3)
    assert.equal(snapTime(1.02, 0.05), 1)
    assert.equal(snapTime(NaN), 0)
    assert.deepEqual(timelineTicks(30), [0, 7.5, 15, 22.5, 30])
    assert.deepEqual(timelineTicks(0), [])
})

test('bars show the presentation the engine plays inside the clip', () => {
    assert.equal(graphicSpan({ at: 1, action: 'stop', layer: 1 }, 30), undefined)
    assert.equal(graphicSpan(take(30), 30), undefined)
    // No explicit duration: the graphic stays until the clip ends.
    assert.deepEqual(graphicSpan(take(5, { fade_in: 1, fade_out: 2 }), 30), {
        start: 5,
        end: 30,
        fadeIn: 1,
        fadeOut: 2,
        open: true,
        repeats: [],
    })
    assert.equal(graphicEventDuration(take(0, { fade_in: 0.5, hold: 4, fade_out: 0.5 })), 5)
    // Durations are clamped to the clip and oversized fades shrink proportionally.
    const clamped = graphicSpan(take(28, { duration: 10, fade_in: 3, fade_out: 1 }), 30)!
    assert.deepEqual([clamped.end, clamped.fadeIn, clamped.fadeOut, clamped.open], [30, 1.5, 0.5, false])
    // Two more cycles of 4 s with a 6 s pause; the last one is cut by the clip end.
    assert.deepEqual(graphicSpan(take(0, { duration: 4, pause: 6, repeat: 3 }), 22)!.repeats, [
        [10, 14],
        [20, 22],
    ])
    assert.equal(graphicSpan(take(0, { duration: 0.01, repeat: 'forever' }), 3600)!.repeats.length, 200)
})

test('moving an action keeps the list ordered and equal times in their listed order', () => {
    const events: GraphicEvent[] = [
        take(0, { duration: 2 }),
        { at: 5, action: 'clear', layer: 1 },
        take(5, { duration: 2 }),
        { at: 9, action: 'clear_all' },
    ]
    const snapshot = JSON.stringify(events)
    const later = moveGraphicEvent(events, 0, 7)
    assert.deepEqual(
        later.events.map((event) => event.at),
        [5, 5, 7, 9],
    )
    assert.equal(later.index, 2)
    const earlier = moveGraphicEvent(events, 3, 5)
    assert.equal(earlier.index, 3)
    const first = moveGraphicEvent(events, 2, 0)
    assert.deepEqual([first.index, first.events[1].action, first.events[2].action], [1, 'take', 'clear'])
    assert.equal(moveGraphicEvent(events, 1, -3).events[0].at, 0)
    assert.equal(JSON.stringify(events), snapshot)
    for (const result of [later, earlier, first])
        assert.ok(!validateGraphicEvents(result.events, 30).some((issue) => issue.code === 'order'))
})

test('resizing sets a total duration and drops the legacy hold', () => {
    const events = [take(0, { hold: 4, fade_in: 1 })]
    const resized = resizeGraphicEvent(events, 0, 6.5)
    assert.equal(resized[0].duration, 6.5)
    assert.ok(!('hold' in resized[0]))
    assert.equal(events[0].hold, 4)
    assert.deepEqual(validateGraphicEvents(resized, 30), [])
})

test('a layer update finds the graphic it repositions', () => {
    const events: GraphicEvent[] = [
        take(0, { source: 'a.png' }),
        { at: 1, action: 'update', layer: 1, position: [10, 10] },
        { at: 2, action: 'clear', layer: 1 },
        { at: 3, action: 'update', layer: 1 },
        take(4, { source: 'b.png', layer: 2 }),
        { at: 5, action: 'clear_all' },
        { at: 6, action: 'update', layer: 2 },
    ]
    assert.equal(graphicLayerSource(events, 1)?.source, 'a.png')
    assert.equal(graphicLayerSource(events, 3), undefined)
    assert.equal(graphicLayerSource(events, 6), undefined)
    assert.equal(graphicLayerSource(events, 5), undefined)
})

test('text positions use only the syntax the backend parses', () => {
    assert.deepEqual(parseTextPosition('center'), { align: 'center', offset: 0 })
    assert.deepEqual(parseTextPosition(' CENTER '), { align: 'center', offset: 0 })
    assert.deepEqual(parseTextPosition('end:72'), { align: 'end', offset: 72 })
    assert.deepEqual(parseTextPosition('-16'), { align: 'start', offset: -16 })
    // Unsupported input falls back to pixel 0, exactly like the backend.
    for (const invalid of ['', 'end: 5', 'end:1.5', '50%', 'middle', '(w-text_w)/2'])
        assert.deepEqual(parseTextPosition(invalid), { align: 'start', offset: 0 })
    for (const value of ['center', 'end:72', 'end:-4', '32', '-16', '0'])
        assert.equal(formatTextPosition(parseTextPosition(value)), value)
    assert.equal(formatTextPosition({ align: 'end', offset: 71.6 }), 'end:72')
})

test('dragging and anchor presets produce edge distances in program pixels', () => {
    // Preview 480 px wide for a 1920 px canvas: one preview pixel is four program pixels.
    assert.deepEqual(textPlacementFromBox(10, 100, 480, 1920), { align: 'start', offset: 40 })
    assert.deepEqual(textPlacementFromBox(370, 100, 480, 1920), { align: 'end', offset: 40 })
    assert.deepEqual(textPlacementFromBox(193, 100, 480, 1920), { align: 'center', offset: 0 })
    assert.deepEqual(textPlacementFromBox(193, 100, 480, 1920, false), { align: 'end', offset: 748 })
    assert.deepEqual(textPlacementFromBox(-30, 100, 480, 1920), { align: 'start', offset: 0 })
    assert.deepEqual(textPlacementFromBox(10, 100, 0, 1920), { align: 'start', offset: 0 })
    assert.deepEqual(textAnchorPlacement('end', { align: 'center', offset: 0 }, 1080, 54), { align: 'end', offset: 54 })
    assert.deepEqual(textAnchorPlacement('start', { align: 'end', offset: 72 }, 1080, 54), {
        align: 'start',
        offset: 72,
    })
    assert.deepEqual(textAnchorPlacement('end', { align: 'start', offset: 700 }, 1080, 54), {
        align: 'end',
        offset: 54,
    })
    assert.deepEqual(textAnchorPlacement('center', { align: 'end', offset: 72 }, 1080, 54), {
        align: 'center',
        offset: 0,
    })
})
