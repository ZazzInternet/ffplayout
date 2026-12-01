import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
    DEFAULT_INGEST_DURATION,
    ingestDuration,
    ingestId,
    ingestLabel,
    ingestPlaylistItem,
    ingestSource,
    ingestState,
    isIngestSource,
    newIngest,
    optionsToText,
    publishUrl,
    textToOptions,
} from '../ingest.ts'

test('ingest sources resolve to live input ids', () => {
    assert.equal(ingestSource(12), 'ingest://12')
    assert.equal(ingestId('ingest://12'), 12)
    assert.equal(ingestId('INGEST://12/'), 12)
    assert.equal(ingestId('ingest://0'), undefined)
    assert.equal(ingestId('ingest://studio'), undefined)
    assert.equal(ingestId('web://12'), undefined)
    assert.equal(isIngestSource('Ingest://3'), true)
    assert.equal(isIngestSource('/media/ingest/clip.mp4'), false)
    assert.equal(isIngestSource(undefined), false)
})

test('the state follows the validity window', () => {
    const input = {
        ...newIngest(),
        valid_from: '2026-12-01T20:00:00Z',
        valid_until: '2026-12-01T21:00:00Z',
    }
    const at = (time: string) => Date.parse(time)

    assert.equal(ingestState(input, at('2026-12-01T19:59:59Z')), 'scheduled')
    assert.equal(ingestState(input, at('2026-12-01T20:00:00Z')), 'open')
    assert.equal(ingestState(input, at('2026-12-01T21:00:00Z')), 'expired')
    assert.equal(ingestState({ ...input, enabled: false }, at('2026-12-01T20:30:00Z')), 'disabled')
    assert.equal(ingestState(newIngest(), at('2026-12-01T20:30:00Z')), 'open')
})

test('a playlist entry lasts as long as the validity window', () => {
    const input = { ...newIngest(), id: 4, name: ' Studio ' }

    assert.equal(ingestDuration(input), DEFAULT_INGEST_DURATION)
    assert.equal(
        ingestDuration({ ...input, valid_from: '2026-12-01T20:00:00Z', valid_until: '2026-12-01T21:30:00Z' }),
        5400,
    )
    assert.equal(
        ingestDuration({ ...input, valid_from: '2026-12-01T20:00:00Z', valid_until: '2026-12-01T20:00:10Z' }),
        60,
    )

    assert.deepEqual(ingestPlaylistItem(input, 5400, 'uid-1'), {
        uid: 'uid-1',
        begin: 0,
        title: 'Studio',
        source: 'ingest://4',
        in: 0,
        out: 5400,
        duration: 5400,
        ad: false,
    })
    assert.equal(ingestLabel({ id: 7, name: '', backend: 'srt' }), 'SRT #7')
})

test('the publish address uses the panel host for listeners on all addresses', () => {
    const rtmp = { backend: 'rtmp', identifier: 'rtmp://0.0.0.0:1936/live/abc123', options: {} }

    assert.equal(publishUrl(rtmp, 'tv.example.org'), 'rtmp://tv.example.org:1936/live/abc123')
    assert.equal(
        publishUrl({ ...rtmp, identifier: 'rtmp://[::]:1936/live/abc123' }, 'tv.example.org'),
        'rtmp://tv.example.org:1936/live/abc123',
    )
    assert.equal(
        publishUrl({ ...rtmp, identifier: 'rtmp://127.0.0.1:1936/live/abc123' }, 'tv.example.org'),
        'rtmp://127.0.0.1:1936/live/abc123',
    )
    assert.equal(
        publishUrl(
            { backend: 'srt', identifier: 'srt://0.0.0.0:9000', options: { passphrase: 'secret key 1' } },
            'tv.example.org',
        ),
        'srt://tv.example.org:9000?passphrase=secret%20key%201',
    )
    assert.equal(
        publishUrl({ backend: 'srt', identifier: 'srt://0.0.0.0:9000', options: {} }, ''),
        'srt://0.0.0.0:9000',
    )
})

test('options round-trip through their text form', () => {
    const options = { latency: '200000', passphrase: 'a=b' }

    assert.equal(optionsToText(options), 'latency=200000\npassphrase=a=b')
    assert.deepEqual(textToOptions(optionsToText(options)), options)
    assert.deepEqual(textToOptions(' rcvbuf = 1 \n\nbroken\n=x\nempty='), { rcvbuf: '1' })
})
