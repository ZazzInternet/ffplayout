<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { formatLength } from '@/composables/scheduleCalendar'
import { usePlaylistActions } from '@/composables/usePlaylistActions'
import { useLibrary } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

const emit = defineEmits<{
    /** Show the clips of a playlist in the editor. */
    select: [id: number]
    /** Put a playlist into the calendar; `now` starts it right away. */
    schedule: [id: number, now: boolean]
}>()

const { t } = useI18n()
const library = useLibrary()
const playlistStore = usePlaylist()
const actions = usePlaylistActions((id) => emit('select', id))

const onAirId = computed(() => (playlistStore.playoutIsRunning ? playlistStore.onAir?.playlist_id : undefined))
const emptyDefault = computed(() => library.defaultPlaylist && library.defaultPlaylist.count === 0)

function closeMenu() {
    // A menu stays open while one of its buttons has the focus.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
}

function run(action: () => unknown) {
    closeMenu()
    action()
}

/** What happens at the end of a playlist, as the list tells it. */
function repetition(playlist: PlaylistSummary) {
    if (playlist.is_default) return t('library.defaultLoops')

    return t(playlist.looped ? 'library.looped' : 'library.once')
}
</script>
<template>
    <aside class="flex h-full min-h-0 flex-col bg-base-100">
        <div class="flex items-center gap-2 border-b border-base-content/20 px-3 py-2">
            <h2 class="flex-1 text-sm font-bold text-base-content/80">{{ t('library.title') }}</h2>
            <button class="btn btn-xs btn-primary" @click="actions.create">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('library.new') }}
            </button>
        </div>

        <p v-if="library.playlists.length === 0" class="p-4 text-sm text-base-content/60">
            {{ t('library.empty') }}
        </p>

        <ul class="min-h-0 flex-1 overflow-y-auto">
            <li
                v-for="playlist in library.playlists"
                :key="playlist.id"
                class="group flex items-stretch border-b border-base-content/10"
                :class="playlist.id === playlistStore.listId ? 'bg-primary/15' : 'hover:bg-base-200'"
            >
                <button
                    type="button"
                    class="flex min-w-0 flex-1 cursor-pointer items-center gap-2.5 py-2 ps-3 text-left"
                    :aria-current="playlist.id === playlistStore.listId ? 'true' : undefined"
                    @click="emit('select', playlist.id)"
                >
                    <span
                        class="h-9 w-1.5 shrink-0 rounded-full"
                        :style="{ backgroundColor: playlist.color }"
                        aria-hidden="true"
                    />
                    <span class="min-w-0 flex-1">
                        <span class="flex items-center gap-1.5">
                            <span class="truncate text-sm font-semibold" :title="playlist.name">
                                {{ playlist.name }}
                            </span>
                            <span
                                v-if="playlist.id === onAirId"
                                class="badge badge-error badge-xs shrink-0 font-bold text-white"
                            >
                                {{ t('schedule.onAir') }}
                            </span>
                        </span>
                        <span class="block truncate text-xs text-base-content/60">
                            <i
                                :class="playlist.is_default || playlist.looped ? 'bi-repeat' : 'bi-1-circle'"
                                aria-hidden="true"
                            />
                            {{ repetition(playlist) }} ·
                            {{ t('library.clips', { count: playlist.count }, playlist.count) }} ·
                            {{ formatLength(playlist.length) }}
                        </span>
                    </span>
                </button>

                <!-- The star is the switch: the default plays whenever nothing is scheduled. -->
                <button
                    type="button"
                    class="btn btn-ghost btn-xs btn-square self-center"
                    :class="playlist.is_default ? 'text-warning' : 'text-base-content/30 hover:text-warning'"
                    :title="t(playlist.is_default ? 'library.isDefaultHint' : 'library.setDefault')"
                    :aria-label="`${t(playlist.is_default ? 'library.unsetDefault' : 'library.setDefault')}: ${playlist.name}`"
                    :aria-pressed="playlist.is_default"
                    @click="actions.askDefault(playlist)"
                >
                    <i :class="playlist.is_default ? 'bi-star-fill' : 'bi-star'" aria-hidden="true" />
                </button>
                <button
                    v-if="!playlist.is_default"
                    type="button"
                    class="btn btn-ghost btn-xs btn-square self-center"
                    :title="t('library.schedule')"
                    :aria-label="`${t('library.schedule')}: ${playlist.name}`"
                    @click="emit('schedule', playlist.id, false)"
                >
                    <i class="bi-calendar-plus" aria-hidden="true" />
                </button>

                <div class="dropdown dropdown-end self-center pe-1">
                    <button
                        type="button"
                        tabindex="0"
                        class="btn btn-ghost btn-xs btn-square"
                        aria-haspopup="menu"
                        :title="t('library.actions')"
                        :aria-label="`${t('library.actions')}: ${playlist.name}`"
                    >
                        <i class="bi-three-dots-vertical" aria-hidden="true" />
                    </button>
                    <ul
                        tabindex="-1"
                        role="menu"
                        class="dropdown-content menu menu-sm z-30 w-56 rounded-box border border-base-content/20 bg-base-100 p-1 shadow-xl"
                    >
                        <li v-if="!playlist.is_default" role="none">
                            <button
                                type="button"
                                role="menuitem"
                                @click="run(() => emit('schedule', playlist.id, true))"
                            >
                                <i class="bi-lightning-charge-fill" aria-hidden="true" />
                                {{ t('library.playNow') }}
                            </button>
                        </li>
                        <li role="none">
                            <button type="button" role="menuitem" @click="run(() => actions.duplicate(playlist))">
                                <i class="bi-copy" aria-hidden="true" />
                                {{ t('library.duplicate') }}
                            </button>
                        </li>
                        <li role="none" class="mt-1 border-t border-base-content/15 pt-1">
                            <button
                                type="button"
                                role="menuitem"
                                class="text-error"
                                @click="run(() => actions.askDelete(playlist))"
                            >
                                <i class="bi-trash" aria-hidden="true" />
                                {{ t('library.delete') }}
                            </button>
                        </li>
                    </ul>
                </div>
            </li>
        </ul>

        <p
            v-if="library.playlists.length > 0 && (!library.defaultPlaylist || emptyDefault)"
            class="border-t border-base-content/20 p-3 text-xs text-warning"
        >
            <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
            {{ t(emptyDefault ? 'library.emptyDefault' : 'library.noDefault') }}
        </p>
    </aside>
</template>
