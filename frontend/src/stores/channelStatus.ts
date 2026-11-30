import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'
import { useConfig } from '@/stores/config'

export type ChannelState = 'onair' | 'live' | 'stopped' | 'unknown'

export interface ChannelStatus {
    state: ChannelState
    /** Title or source of the current clip; empty when nothing is playing. */
    source: string
    title: string
    /** Seconds played of the current clip when the status was read. */
    elapsed: number
    /** Length of the current clip in seconds; 0 when unknown. */
    length: number
    ingestName: string
    /** `Date.now()` of the reading, to advance the progress between polls. */
    readAt: number
}

function toStatus(data: PlayoutStatus, fallbackRunning: boolean): ChannelStatus {
    // Older servers do not report `running`; the channel flag is the best guess.
    const running = data.running ?? fallbackRunning
    const media = data.media
    const length = Math.max(0, (media?.out ?? 0) - (media?.in ?? 0))

    let state: ChannelState = 'stopped'

    if (running) {
        state = data.ingest ? 'live' : 'onair'
    }

    return {
        state,
        source: running ? (media?.source ?? '') : '',
        title: running ? (media?.title ?? '') : '',
        elapsed: Number.isFinite(data.elapsed) ? data.elapsed : 0,
        length,
        ingestName: data.ingest_listener_name ?? '',
        readAt: Date.now(),
    }
}

export const useChannelStatus = defineStore('channelStatus', {
    state: () => ({
        byId: {} as Record<number, ChannelStatus>,
    }),

    getters: {
        onAirCount(): number {
            const configStore = useConfig()

            return configStore.channels.filter((channel) => {
                const state = this.byId[channel.id]?.state

                return state === 'onair' || state === 'live'
            }).length
        },
    },

    actions: {
        /** Reads the playout state of every channel the user can access. */
        async refresh() {
            const configStore = useConfig()
            const channels = [...configStore.channels]

            await Promise.all(
                channels.map(async (channel) => {
                    try {
                        const data = await authFetch<PlayoutStatus>(`/api/control/${channel.id}/media/current`)

                        this.byId[channel.id] = toStatus(data, channel.active === true)
                    } catch {
                        // Keep the last known state during a short outage.
                        this.byId[channel.id] ??= {
                            state: 'unknown',
                            source: '',
                            title: '',
                            elapsed: 0,
                            length: 0,
                            ingestName: '',
                            readAt: Date.now(),
                        }
                    }
                }),
            )

            for (const id of Object.keys(this.byId).map(Number)) {
                if (!channels.some((channel) => channel.id === id)) delete this.byId[id]
            }
        },
    },
})
