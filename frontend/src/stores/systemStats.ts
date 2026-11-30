import { defineStore } from 'pinia'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

/** How much history the charts show. */
export const HISTORY_SECONDS = 300

/** A pause longer than this breaks the lines instead of joining across it. */
const GAP_SECONDS = 4

/** Network rates are averaged over this many readings, which arrive once a second. */
const RATE_READINGS = 3

/** Reconnect with a new session id after this many failed attempts. */
const MAX_ERRORS = 5

export interface SystemSample {
    /** `Date.now()` of the reading. */
    at: number
    /** CPU usage in percent; `null` marks a gap in the history. */
    cpu: number | null
    /** Used memory in percent of the total. */
    memory: number | null
    /** Received and sent bytes per second. */
    received: number | null
    sent: number | null
}

const emptyStat: SystemStatistics = {
    cpu: { cores: 1, usage: 0 },
    load: { one: 0, five: 0, fifteen: 0 },
    memory: { total: 0, used: 0, process: 0 },
    network: { name: '', current_in: 0, current_out: 0, total_in: 0, total_out: 0 },
    storage: { path: '', total: 0, free: 0 },
    swap: { total: 0, used: 0, free: 0 },
    system: { name: '', kernel: '', version: '', ffp_version: '' },
}

interface Counter {
    at: number
    received: number
    sent: number
}

let source: EventSource | undefined
/** The latest network totals, to derive the rates. */
let counters: Counter[] = []
let reconnectTimer: ReturnType<typeof setTimeout> | undefined

function percent(used: number, total: number) {
    return total > 0 ? Math.min(100, Math.max(0, (used / total) * 100)) : 0
}

/**
 * The live statistics of the server and the history of the last minutes.
 * The connection stays open while at least one component uses it; the
 * history survives navigation, so the charts are not empty after a switch.
 */
export const useSystemStats = defineStore('systemStats', {
    state: () => ({
        current: emptyStat as SystemStatistics,
        history: [] as SystemSample[],
        connected: false,
        loaded: false,
        users: 0,
        errors: 0,
    }),

    getters: {
        latest(state): SystemSample | undefined {
            return state.history.at(-1)
        },
    },

    actions: {
        /** Starts the connection for one more user; pair it with `release`. */
        acquire() {
            this.users += 1

            if (this.users === 1) this.connect()
        },

        release() {
            this.users = Math.max(0, this.users - 1)

            if (this.users === 0) this.disconnect()
        },

        connect() {
            const authStore = useAuth()
            const configStore = useConfig()
            const channel = configStore.channels[configStore.i]?.id

            this.disconnect()

            if (!channel || !authStore.uuid) return

            source = new EventSource(`/data/event/${channel}?endpoint=system&uuid=${authStore.uuid}`)
            source.onopen = () => {
                this.connected = true
                this.errors = 0
            }
            source.onmessage = (event) => {
                try {
                    this.add(JSON.parse(event.data) as SystemStatistics)
                } catch {
                    // A malformed message is skipped; the next one follows within a second.
                }
            }
            source.onerror = () => {
                this.connected = false
                this.errors += 1

                if (this.errors < MAX_ERRORS) return

                // The session id may have expired; ask for a new one.
                this.disconnect()
                reconnectTimer = setTimeout(async () => {
                    if (this.users === 0) return

                    await authStore.obtainUuid()
                    this.errors = 0
                    this.connect()
                }, 2000)
            }
        },

        disconnect() {
            clearTimeout(reconnectTimer)
            counters = []
            source?.close()
            source = undefined
            this.connected = false
        },

        add(stat: SystemStatistics) {
            const now = Date.now()
            const previous = this.history.at(-1)
            const seconds = previous ? (now - previous.at) / 1000 : 0

            if (previous && seconds > GAP_SECONDS) {
                this.history.push({ at: previous.at + 1, cpu: null, memory: null, received: null, sent: null })
                counters = []
            }

            const { received, sent } = this.rates(now, stat.network)

            this.history.push({
                at: now,
                cpu: Math.min(100, Math.max(0, stat.cpu.usage)),
                memory: percent(stat.memory.used, stat.memory.total),
                received,
                sent,
            })

            const oldest = now - HISTORY_SECONDS * 1000

            while (this.history.length > 0 && this.history[0]!.at < oldest) this.history.shift()

            this.current = stat
            this.loaded = true
        },

        /**
         * Bytes per second from the totals. The per-reading deltas of the
         * server are shared by all viewers and split between them, and single
         * readings jump with the timing of the transfers.
         */
        rates(now: number, network: SystemStatistics['network']) {
            if (!network) return { received: null, sent: null }

            const oldest = counters[0]

            counters.push({ at: now, received: network.total_in, sent: network.total_out })

            if (counters.length > RATE_READINGS + 1) counters.shift()

            const seconds = oldest ? (now - oldest.at) / 1000 : 0

            // A restarted server or a renamed interface resets the totals.
            if (!oldest || seconds <= 0 || network.total_in < oldest.received || network.total_out < oldest.sent) {
                return { received: null, sent: null }
            }

            return {
                received: (network.total_in - oldest.received) / seconds,
                sent: (network.total_out - oldest.sent) / seconds,
            }
        },
    },
})
