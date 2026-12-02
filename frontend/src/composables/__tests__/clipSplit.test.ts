import assert from 'node:assert/strict'
import { test } from 'node:test'

import { splitPoints } from '../clipSplit.ts'

test('a clip is split within its in and out points', () => {
    assert.deepEqual(splitPoints(0, 90, 2), [30, 60])
    // Starts 60 s into the file and plays 90 s.
    assert.deepEqual(splitPoints(60, 150, 2), [90, 120])
    assert.deepEqual(splitPoints(10, 20, 1), [15])
})

test('nothing is cut without cuts or without playtime', () => {
    assert.deepEqual(splitPoints(0, 90, 0), [])
    assert.deepEqual(splitPoints(50, 50, 2), [])
    assert.deepEqual(splitPoints(60, 30, 2), [])
})
