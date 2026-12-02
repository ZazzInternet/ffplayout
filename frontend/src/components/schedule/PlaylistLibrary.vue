<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import GenericModal from '@/components/utils/GenericModal.vue'

import { formatLength } from '@/composables/scheduleCalendar'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useLibrary, type PlaylistSettings } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

const emit = defineEmits<{
    /** Show the clips of a playlist in the editor. */
    select: [id: number]
    /** Put a playlist into the calendar; `now` starts it right away. */
    schedule: [id: number, now: boolean]
}>()

const { t } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const library = useLibrary()
const playlistStore = usePlaylist()

const COLORS = ['#3b82f6', '#16a34a', '#dc2626', '#f59e0b', '#9333ea', '#0891b2', '#db2777', '#4b5563']

const channel = computed(() => configStore.channels[configStore.i]?.id)
const onAirId = computed(() => (playlistStore.playoutIsRunning ? playlistStore.onAir?.playlist_id : undefined))

/** The playlist whose settings are edited; id 0 is a new one. */
const editing = ref<(PlaylistSettings & { id: number }) | null>(null)
const deleting = ref<PlaylistSummary | null>(null)
const busy = ref(false)

function fail(error: unknown) {
    indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
}

function closeMenu() {
    // A menu stays open while one of its buttons has the focus.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
}

function create() {
    // A new playlist gets a colour that is not in use yet.
    const used = new Set(library.playlists.map((playlist) => playlist.color))

    editing.value = {
        id: 0,
        name: '',
        color: COLORS.find((color) => !used.has(color)) ?? COLORS[0]!,
        looped: true,
    }
}

function edit(playlist: PlaylistSummary) {
    closeMenu()
    editing.value = { id: playlist.id, name: playlist.name, color: playlist.color, looped: playlist.looped }
}

async function saveSettings(save: boolean) {
    const settings = editing.value

    if (!save || !settings || !channel.value) {
        editing.value = null
        return
    }

    if (!settings.name.trim() || busy.value) return

    busy.value = true

    try {
        const { id, ...values } = settings

        if (id) {
            await library.updateSettings(channel.value, id, values)
        } else {
            const created = await library.create(channel.value, values)

            emit('select', created.id)
        }

        editing.value = null
    } catch (error) {
        fail(error)
    } finally {
        busy.value = false
    }
}

async function duplicate(playlist: PlaylistSummary) {
    closeMenu()

    if (!channel.value) return

    try {
        const copy = await library.duplicate(channel.value, playlist.id, t('library.copyOf', { name: playlist.name }))

        emit('select', copy.id)
    } catch (error) {
        fail(error)
    }
}

async function setDefault(playlist: PlaylistSummary) {
    closeMenu()

    if (!channel.value) return

    try {
        await library.setDefault(channel.value, playlist.is_default ? null : playlist.id)
        indexStore.msgAlert(
            'success',
            t(playlist.is_default ? 'library.defaultRemoved' : 'library.defaultSet', { name: playlist.name }),
            3,
        )
    } catch (error) {
        fail(error)
    }
}

const deletingEntries = computed(
    () => library.entries.filter((entry) => entry.playlist_id === deleting.value?.id).length,
)

async function remove(confirmed: boolean) {
    const playlist = deleting.value

    deleting.value = null

    if (!confirmed || !playlist || !channel.value) return

    try {
        await library.remove(channel.value, playlist.id)
        indexStore.msgAlert('warning', t('library.deleted', { name: playlist.name }), 2)

        if (playlistStore.listId === playlist.id) emit('select', library.playlists[0]?.id ?? 0)
    } catch (error) {
        fail(error)
    }
}

function schedule(playlist: PlaylistSummary, now: boolean) {
    closeMenu()
    emit('schedule', playlist.id, now)
}
</script>
<template>
    <aside class="flex h-full min-h-0 flex-col bg-base-100">
        <div class="flex items-center gap-2 border-b border-base-content/20 px-3 py-2">
            <h2 class="flex-1 text-sm font-bold text-base-content/80">{{ t('library.title') }}</h2>
            <button class="btn btn-xs btn-primary" @click="create">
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
                            <i
                                v-if="playlist.is_default"
                                class="bi-star-fill shrink-0 text-xs text-warning"
                                :title="t('library.isDefault')"
                                :aria-label="t('library.isDefault')"
                            />
                            <span
                                v-if="playlist.id === onAirId"
                                class="badge badge-error badge-xs shrink-0 font-bold text-white"
                            >
                                {{ t('schedule.onAir') }}
                            </span>
                        </span>
                        <span class="block truncate text-xs text-base-content/60">
                            <i :class="playlist.looped ? 'bi-repeat' : 'bi-1-circle'" aria-hidden="true" />
                            {{ t(playlist.looped ? 'library.looped' : 'library.once') }} ·
                            {{ t('library.clips', { count: playlist.count }) }} ·
                            {{ formatLength(playlist.length) }}
                        </span>
                    </span>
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
                        <li role="none">
                            <button type="button" role="menuitem" @click="schedule(playlist, true)">
                                <i class="bi-lightning-charge-fill" aria-hidden="true" />
                                {{ t('library.playNow') }}
                            </button>
                        </li>
                        <li role="none">
                            <button type="button" role="menuitem" @click="schedule(playlist, false)">
                                <i class="bi-calendar-plus" aria-hidden="true" />
                                {{ t('library.schedule') }}
                            </button>
                        </li>
                        <li role="none">
                            <button type="button" role="menuitem" @click="setDefault(playlist)">
                                <i :class="playlist.is_default ? 'bi-star' : 'bi-star-fill'" aria-hidden="true" />
                                {{ t(playlist.is_default ? 'library.unsetDefault' : 'library.setDefault') }}
                            </button>
                        </li>
                        <li role="none">
                            <button type="button" role="menuitem" @click="edit(playlist)">
                                <i class="bi-sliders" aria-hidden="true" />
                                {{ t('library.settings') }}
                            </button>
                        </li>
                        <li role="none">
                            <button type="button" role="menuitem" @click="duplicate(playlist)">
                                <i class="bi-copy" aria-hidden="true" />
                                {{ t('library.duplicate') }}
                            </button>
                        </li>
                        <li role="none">
                            <button
                                type="button"
                                role="menuitem"
                                class="text-error"
                                @click="(closeMenu(), (deleting = playlist))"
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
            v-if="library.playlists.length > 0 && !library.defaultPlaylist"
            class="border-t border-base-content/20 p-3 text-xs text-warning"
        >
            <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
            {{ t('library.noDefault') }}
        </p>

        <GenericModal
            :show="Boolean(editing)"
            :title="t(editing?.id ? 'library.settings' : 'library.new')"
            :modal-action="saveSettings"
            :confirm-disabled="!editing?.name.trim() || busy"
        >
            <div v-if="editing" class="w-full md:w-96">
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('library.name') }}</legend>
                    <input
                        v-model="editing.name"
                        type="text"
                        class="input input-sm w-full"
                        maxlength="120"
                        :placeholder="t('library.namePlaceholder')"
                        @keydown.enter="saveSettings(true)"
                    />
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('library.color') }}</legend>
                    <div class="flex flex-wrap items-center gap-2">
                        <button
                            v-for="color in COLORS"
                            :key="color"
                            type="button"
                            class="size-7 rounded-full border-2 transition-transform hover:scale-110"
                            :class="editing.color === color ? 'border-base-content' : 'border-transparent'"
                            :style="{ backgroundColor: color }"
                            :aria-label="color"
                            :aria-pressed="editing.color === color"
                            @click="editing.color = color"
                        />
                        <input
                            v-model="editing.color"
                            type="color"
                            class="size-7 cursor-pointer rounded border border-base-content/30 bg-transparent"
                            :aria-label="t('library.color')"
                        />
                    </div>
                    <span class="label text-wrap">{{ t('library.colorHelp') }}</span>
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('library.repetition') }}</legend>
                    <label class="flex cursor-pointer items-start gap-3 rounded-md p-2 hover:bg-base-200">
                        <input v-model="editing.looped" type="radio" class="radio radio-sm mt-0.5" :value="true" />
                        <span>
                            <span class="block text-sm font-semibold">{{ t('library.looped') }}</span>
                            <span class="block text-xs text-base-content/70">{{ t('library.loopedHelp') }}</span>
                        </span>
                    </label>
                    <label class="flex cursor-pointer items-start gap-3 rounded-md p-2 hover:bg-base-200">
                        <input v-model="editing.looped" type="radio" class="radio radio-sm mt-0.5" :value="false" />
                        <span>
                            <span class="block text-sm font-semibold">{{ t('library.once') }}</span>
                            <span class="block text-xs text-base-content/70">{{ t('library.onceHelp') }}</span>
                        </span>
                    </label>
                </fieldset>
            </div>
        </GenericModal>

        <GenericModal :show="Boolean(deleting)" :title="t('library.delete')" :modal-action="remove">
            <div class="w-full md:w-96">
                <p>{{ t('library.deleteQuestion', { name: deleting?.name ?? '' }) }}</p>
                <p v-if="deletingEntries > 0" class="mt-2 text-sm text-warning">
                    <i class="bi-calendar-x" aria-hidden="true" />
                    {{ t('library.deleteEntries', { count: deletingEntries }) }}
                </p>
                <p v-if="deleting?.is_default" class="mt-2 text-sm text-warning">
                    <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
                    {{ t('library.deleteDefault') }}
                </p>
            </div>
        </GenericModal>
    </aside>
</template>
