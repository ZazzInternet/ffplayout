import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'

const jsonHeaders = { 'Content-Type': 'application/json' }

export type PlaylistSettings = Pick<StoredPlaylist, 'name' | 'color' | 'looped'>
export type ScheduleEntryDraft = Omit<ScheduleEntry, 'id'> & { id?: number }

/** Prepared playlists of the selected channel and the calendar that plays them. */
export const useLibrary = defineStore('library', {
    state: () => ({
        channel: 0,
        playlists: [] as PlaylistSummary[],
        entries: [] as ScheduleEntry[],
        isLoading: false,
        /** Counts stored changes, so views know when to read the calendar again. */
        version: 0,
    }),

    getters: {
        defaultPlaylist: (state) => state.playlists.find((playlist) => playlist.is_default),
        byId: (state) => (id: number | null | undefined) => state.playlists.find((playlist) => playlist.id === id),
    },

    actions: {
        async load(channel: number | undefined) {
            if (!channel) return

            this.isLoading = true

            try {
                // The first request takes over the playlist from before the calendar.
                const playlists = await authFetch<PlaylistSummary[]>(`/api/library/${channel}`)
                const entries = await authFetch<ScheduleEntry[]>(`/api/schedule/${channel}`)

                this.channel = channel
                this.playlists = playlists
                this.entries = entries
                this.version += 1
            } finally {
                this.isLoading = false
            }
        },

        read(channel: number, id: number) {
            return authFetch<StoredPlaylist>(`/api/library/${channel}/${id}`)
        },

        async create(channel: number, settings: PlaylistSettings, program: PlaylistItem[] = []) {
            const created = await authFetch<StoredPlaylist>(`/api/library/${channel}`, {
                method: 'POST',
                headers: jsonHeaders,
                body: JSON.stringify({ ...settings, program }),
            })

            await this.load(channel)

            return created
        },

        async update(channel: number, id: number, settings: PlaylistSettings, program: PlaylistItem[]) {
            const updated = await authFetch<StoredPlaylist>(`/api/library/${channel}/${id}`, {
                method: 'PUT',
                headers: jsonHeaders,
                body: JSON.stringify({ ...settings, program }),
            })

            await this.load(channel)

            return updated
        },

        /** Changes name, colour or repetition and keeps the stored clips. */
        async updateSettings(channel: number, id: number, settings: PlaylistSettings) {
            const stored = await this.read(channel, id)

            return this.update(channel, id, settings, stored.program)
        },

        async duplicate(channel: number, id: number, name: string) {
            const stored = await this.read(channel, id)

            return this.create(channel, { name, color: stored.color, looped: stored.looped }, stored.program)
        },

        async remove(channel: number, id: number) {
            await authFetch(`/api/library/${channel}/${id}`, { method: 'DELETE' })
            await this.load(channel)
        },

        async setDefault(channel: number, id: number | null) {
            await authFetch(`/api/library/${channel}/default`, {
                method: 'PUT',
                headers: jsonHeaders,
                body: JSON.stringify({ id }),
            })
            await this.load(channel)
        },

        async saveEntry(channel: number, entry: ScheduleEntryDraft) {
            const saved = await authFetch<ScheduleEntry>(
                entry.id ? `/api/schedule/${channel}/${entry.id}` : `/api/schedule/${channel}`,
                {
                    method: entry.id ? 'PUT' : 'POST',
                    headers: jsonHeaders,
                    body: JSON.stringify(entry),
                },
            )

            await this.load(channel)

            return saved
        },

        async removeEntry(channel: number, id: number) {
            await authFetch(`/api/schedule/${channel}/${id}`, { method: 'DELETE' })
            await this.load(channel)
        },

        /** What is on air between two wall-clock times of the channel. */
        timeline(channel: number, from: string, to: string) {
            const range = new URLSearchParams({ from, to })

            return authFetch<ScheduleTimeline>(`/api/schedule/${channel}/timeline?${range}`)
        },
    },
})
