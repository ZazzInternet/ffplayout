import { useI18n } from 'vue-i18n'

import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useLibrary, type PlaylistSettings } from '@/stores/library'

/** Colours offered for playlists; a new playlist takes one not in use yet. */
export const PLAYLIST_COLORS = ['#3b82f6', '#16a34a', '#dc2626', '#f59e0b', '#9333ea', '#0891b2', '#db2777', '#4b5563']

/**
 * What can be done to a prepared playlist, shared by the playlist list and
 * the editor header. Changes to name, colour and repetition apply at once;
 * the default and deleting ask first (see `PlaylistDialogs.vue`).
 */
export function usePlaylistActions(select: (id: number) => unknown) {
    const { t } = useI18n()
    const configStore = useConfig()
    const indexStore = useIndex()
    const library = useLibrary()

    function channel() {
        return configStore.channels[configStore.i]?.id
    }

    function fail(error: unknown) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }

    function settings(playlist: PlaylistSummary): PlaylistSettings {
        return { name: playlist.name, color: playlist.color, looped: playlist.looped }
    }

    async function update(playlist: PlaylistSummary, change: Partial<PlaylistSettings>) {
        const id = channel()

        if (!id) return

        try {
            await library.updateSettings(id, playlist.id, { ...settings(playlist), ...change })
        } catch (error) {
            fail(error)
        }
    }

    async function create() {
        const id = channel()

        if (!id) return

        const names = new Set(library.playlists.map((playlist) => playlist.name))
        const used = new Set(library.playlists.map((playlist) => playlist.color))
        let number = library.playlists.length + 1

        while (names.has(t('library.newName', { number }))) number += 1

        try {
            const created = await library.create(id, {
                name: t('library.newName', { number }),
                color: PLAYLIST_COLORS.find((color) => !used.has(color)) ?? PLAYLIST_COLORS[0]!,
                looped: true,
            })

            await select(created.id)
            library.renameRequest = created.id
        } catch (error) {
            fail(error)
        }
    }

    async function duplicate(playlist: PlaylistSummary) {
        const id = channel()

        if (!id) return

        try {
            const copy = await library.duplicate(id, playlist.id, t('library.copyOf', { name: playlist.name }))

            await select(copy.id)
        } catch (error) {
            fail(error)
        }
    }

    return {
        create,
        duplicate,
        rename: (playlist: PlaylistSummary, name: string) => update(playlist, { name }),
        recolor: (playlist: PlaylistSummary, color: string) => update(playlist, { color }),
        setLooped: (playlist: PlaylistSummary, looped: boolean) => update(playlist, { looped }),
        askDefault: (playlist: PlaylistSummary) => (library.pendingDefault = playlist),
        askDelete: (playlist: PlaylistSummary) => (library.pendingDelete = playlist),
    }
}
