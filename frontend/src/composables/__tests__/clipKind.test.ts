import assert from 'node:assert/strict'
import { test } from 'node:test'

import { CLIP_FIELDS, clipKind } from '../clipKind.ts'

test('a source is told by its kind', () => {
    assert.equal(clipKind('/media/clip.mp4'), 'file')
    assert.equal(clipKind('https://example.org/clip.mp4'), 'file')
    assert.equal(clipKind('web://3'), 'web')
    assert.equal(clipKind('ingest://2'), 'ingest')
    assert.equal(clipKind('rtmp://example.org/live/key'), 'live')
    assert.equal(clipKind('SRT://example.org:9000'), 'live')
    assert.equal(clipKind(''), 'file')
})

test('only files can be cut and split', () => {
    assert.deepEqual(
        Object.entries(CLIP_FIELDS)
            .filter(([, fields]) => fields.split || fields.inPoint)
            .map(([kind]) => kind),
        ['file'],
    )
    assert.equal(CLIP_FIELDS.ingest.graphics, false)
    assert.equal(CLIP_FIELDS.web.audio, false)
})
