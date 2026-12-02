import { defineStore } from 'pinia'

import { type ScheduledPlaylistPosition } from '@/composables/livePlaylistSchedule'
import { playlistOperations } from '@/composables/helper'
import { useConfig } from '@/stores/config'
import { useLibrary } from '@/stores/library'

const { processPlaylist } = playlistOperations()

/** The fields an operator edits; ids and computed times do not count as changes. */
function editedContent(playlist: PlaylistItem[]): string {
    return JSON.stringify(
        playlist.map((item) => [
            item.source,
            item.in,
            item.out,
            item.duration,
            item.audio ?? '',
            item.title ?? '',
            item.ad ?? false,
            item.graphics ?? null,
        ]),
    )
}

export const usePlaylist = defineStore('playlist', {
    state: () => ({
        playlist: [] as PlaylistItem[],
        savedContent: editedContent([]),
        isLoading: true,
        /** Id of the prepared playlist in the editor; 0 while none is open. */
        listId: 0,
        progressValue: 0,
        current: {} as PlaylistItem,
        currentIndex: 0,
        /** Where the clip on air comes from; unset when no calendar decides it. */
        onAir: null as OnAirSchedule | null,
        liveScheduledClip: undefined as ScheduledPlaylistPosition | undefined,
        ingestRuns: false,
        ingestInputs: [] as LiveInputStatus[],
        ingestSlot: null as IngestSlot | null,
        ingestListenerId: null as number | null,
        ingestListenerName: null as string | null,
        ingestListenerBackend: null as string | null,
        audioLevel: null as AudioLevel | null,
        elapsedSec: 0,
        shift: 0,
        playoutIsRunning: false,
        /** The filler is on air instead of the schedule; the outputs keep running. */
        paused: false,
        last_channel: 0,
        scrollToItem: false,
    }),

    getters: {
        /** The playlist differs from what was last loaded from or saved to the server. */
        hasUnsavedChanges: (state) => editedContent(state.playlist) !== state.savedContent,
        /** The playlist in the editor is the one on air. */
        isOnAir: (state) => state.listId > 0 && state.playoutIsRunning && state.onAir?.playlist_id === state.listId,
    },
    actions: {
        /** Remember the current playlist as the state stored on the server. */
        markSaved() {
            this.savedContent = editedContent(this.playlist)
        },

        /** Empties the editor, for a channel without playlists. */
        close() {
            this.listId = 0
            this.playlist = []
            this.markSaved()
        },

        /** Opens a prepared playlist in the editor, replacing what is there. */
        async open(id: number) {
            const configStore = useConfig()
            const channel = configStore.channels[configStore.i]?.id

            if (!channel || !id) {
                this.close()
                return
            }

            this.isLoading = true

            try {
                const stored = await useLibrary().read(channel, id)

                this.listId = stored.id
                this.playlist = processPlaylist(stored.program ?? [], false)
                this.markSaved()
            } finally {
                this.last_channel = channel
                this.isLoading = false
            }
        },

        /** Stores the clips in the editor; they go on air behind the clip that plays. */
        async save() {
            const configStore = useConfig()
            const library = useLibrary()
            const channel = configStore.channels[configStore.i]?.id
            const settings = library.byId(this.listId)

            if (!channel || !settings) return

            const program = processPlaylist(toPlain(this.playlist), true)

            await library.update(
                channel,
                this.listId,
                { name: settings.name, color: settings.color, looped: settings.looped },
                program,
            )
            this.markSaved()
        },

        setStatus(item: PlayoutStatus) {
            this.playoutIsRunning = true
            this.paused = item.paused ?? false
            this.current = item.media
            this.currentIndex = item.index
            this.onAir = item.schedule ?? null
            this.elapsedSec = item.elapsed
            this.ingestRuns = item.ingest
            this.ingestInputs = item.ingest_inputs ?? []
            this.ingestSlot = item.ingest_slot ?? null
            this.ingestListenerId = item.ingest ? (item.ingest_listener_id ?? null) : null
            this.ingestListenerName = item.ingest ? (item.ingest_listener_name ?? null) : null
            this.ingestListenerBackend = item.ingest ? (item.ingest_listener_backend ?? null) : null
            this.audioLevel = item.audio ?? null
            this.shift = item.shift

            this.progressValue = (this.elapsedSec * 100) / this.current.out
        },
    },
})

/** Reactive clips as plain objects, which is what cloning accepts. */
function toPlain(playlist: PlaylistItem[]): PlaylistItem[] {
    return JSON.parse(JSON.stringify(playlist))
}
