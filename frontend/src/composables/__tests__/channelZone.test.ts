import assert from 'node:assert/strict'
import { test } from 'node:test'

import { differsFromBrowser, zoneLabel, zoneOffset, zoneOffsetMinutes, zonePlace, zoneTime } from '../channelZone.ts'

const DECEMBER = new Date('2026-12-02T20:00:00Z')
const JULY = new Date('2026-07-02T20:00:00Z')

test('a zone is told by its place', () => {
    assert.equal(zonePlace('America/Sao_Paulo'), 'Sao Paulo')
    assert.equal(zonePlace('America/Argentina/Buenos_Aires'), 'Buenos Aires')
    assert.equal(zonePlace('Etc/UTC'), 'UTC')
    assert.equal(zonePlace('UTC'), 'UTC')
    assert.equal(zonePlace(''), 'UTC')
})

test('offsets follow daylight saving time', () => {
    assert.equal(zoneOffsetMinutes('America/Sao_Paulo', DECEMBER), -180)
    assert.equal(zoneOffset('America/Sao_Paulo', DECEMBER), 'UTC−3')
    assert.equal(zoneOffset('Europe/Berlin', DECEMBER), 'UTC+1')
    assert.equal(zoneOffset('Europe/Berlin', JULY), 'UTC+2')
    assert.equal(zoneOffset('Asia/Kolkata', DECEMBER), 'UTC+5:30')
    assert.equal(zoneOffset('Etc/UTC', DECEMBER), 'UTC')
    assert.equal(zoneOffsetMinutes('Not/AZone', DECEMBER), undefined)
})

test('labels and times', () => {
    assert.equal(zoneLabel('America/Sao_Paulo', DECEMBER), 'Sao Paulo · UTC−3')
    assert.equal(zoneLabel('Etc/UTC', DECEMBER), 'UTC')
    assert.equal(zoneTime('America/Sao_Paulo', 'pt-BR', DECEMBER), '17:00')
    assert.equal(zoneTime('Etc/UTC', 'pt-BR', DECEMBER), '20:00')
})

test('a channel clock differs when the offset differs', () => {
    assert.equal(differsFromBrowser('America/Sao_Paulo', DECEMBER, 'America/Sao_Paulo'), false)
    // Another name with the same time is no difference.
    assert.equal(differsFromBrowser('America/Bahia', DECEMBER, 'America/Sao_Paulo'), false)
    assert.equal(differsFromBrowser('Etc/UTC', DECEMBER, 'America/Sao_Paulo'), true)
})
