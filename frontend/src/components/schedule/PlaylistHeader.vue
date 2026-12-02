<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import InlineEdit from '@/components/utils/InlineEdit.vue'

import { formatLength } from '@/composables/scheduleCalendar'
import { PLAYLIST_COLORS, usePlaylistActions } from '@/composables/usePlaylistActions'
import { useLibrary } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

const props = defineProps<{
    playlist: PlaylistSummary
    /** Clips and seconds in the editor, which may differ from the stored ones. */
    count: number
    length: number
}>()

const emit = defineEmits<{
    select: [id: number]
    schedule: [id: number, now: boolean]
}>()

const { t } = useI18n()
const library = useLibrary()
const playlistStore = usePlaylist()
const actions = usePlaylistActions((id) => emit('select', id))
const nameEdit = ref<InstanceType<typeof InlineEdit>>()

// A playlist that was just created starts with its name being typed.
watch(
    () => [library.renameRequest, props.playlist.id],
    async () => {
        if (library.renameRequest !== props.playlist.id) return

        library.renameRequest = 0

        await nextTick()
        nameEdit.value?.start()
    },
    { immediate: true },
)

function pickColor(color: string) {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()

    actions.recolor(props.playlist, color)
}
</script>
<template>
    <div
        class="flex flex-wrap items-center gap-x-3 gap-y-1 rounded-sm border border-base-content/30 bg-base-100 px-3 py-1.5 text-sm shadow"
    >
        <!-- Colour of the playlist in the calendar. -->
        <div class="dropdown">
            <button
                type="button"
                tabindex="0"
                class="flex size-6 items-center justify-center rounded-full hover:bg-base-content/10"
                :title="t('library.color')"
                :aria-label="t('library.color')"
            >
                <span class="size-3.5 rounded-full" :style="{ backgroundColor: playlist.color }" aria-hidden="true" />
            </button>
            <div
                tabindex="-1"
                class="dropdown-content z-30 mt-1 w-56 rounded-box border border-base-content/20 bg-base-100 p-3 shadow-xl"
            >
                <div class="mb-2 text-xs font-semibold text-base-content/70">{{ t('library.colorHelp') }}</div>
                <div class="flex flex-wrap items-center gap-2">
                    <button
                        v-for="color in PLAYLIST_COLORS"
                        :key="color"
                        type="button"
                        class="size-7 rounded-full border-2 transition-transform hover:scale-110"
                        :class="playlist.color === color ? 'border-base-content' : 'border-transparent'"
                        :style="{ backgroundColor: color }"
                        :aria-label="t('library.colorOption', { color })"
                        :aria-pressed="playlist.color === color"
                        @click="pickColor(color)"
                    />
                    <input
                        type="color"
                        class="size-7 cursor-pointer rounded border border-base-content/30 bg-transparent"
                        :value="playlist.color"
                        :aria-label="t('library.colorCustom')"
                        @change="pickColor(($event.target as HTMLInputElement).value)"
                    />
                </div>
            </div>
        </div>

        <InlineEdit
            ref="nameEdit"
            :value="playlist.name"
            :label="t('library.renameLabel')"
            text-class="font-bold"
            class="max-w-[24rem]"
            @save="actions.rename(playlist, $event)"
        />

        <button
            type="button"
            class="btn btn-ghost btn-xs gap-1"
            :class="playlist.is_default ? 'text-warning' : 'text-base-content/60'"
            :title="t(playlist.is_default ? 'library.isDefaultHint' : 'library.setDefault')"
            :aria-pressed="playlist.is_default"
            @click="actions.askDefault(playlist)"
        >
            <i :class="playlist.is_default ? 'bi-star-fill' : 'bi-star'" aria-hidden="true" />
            {{ t(playlist.is_default ? 'library.isDefault' : 'library.setDefaultShort') }}
        </button>

        <span v-if="playlistStore.isOnAir" class="badge badge-error badge-sm font-bold text-white">
            {{ t('schedule.onAir') }}
        </span>

        <!-- The default always loops; only other playlists choose. -->
        <span v-if="playlist.is_default" class="text-xs text-base-content/70">
            <i class="bi-repeat" aria-hidden="true" />
            {{ t('library.defaultLoops') }}
        </span>
        <label
            v-else
            class="flex cursor-pointer items-center gap-1.5 text-xs"
            :title="t(playlist.looped ? 'library.loopedHelp' : 'library.onceHelp')"
        >
            <input
                type="checkbox"
                class="toggle toggle-xs"
                :checked="playlist.looped"
                @change="actions.setLooped(playlist, ($event.target as HTMLInputElement).checked)"
            />
            {{ t(playlist.looped ? 'library.looped' : 'library.once') }}
        </label>

        <span class="text-xs text-base-content/70">
            {{ t('library.clips', { count }, count) }} · {{ formatLength(length) }}
        </span>

        <span class="flex-1" />

        <template v-if="!playlist.is_default">
            <button class="btn btn-xs" @click="emit('schedule', playlist.id, true)">
                <i class="bi-lightning-charge-fill" aria-hidden="true" />
                {{ t('library.playNow') }}
            </button>
            <button class="btn btn-xs" @click="emit('schedule', playlist.id, false)">
                <i class="bi-calendar-plus" aria-hidden="true" />
                {{ t('library.schedule') }}
            </button>
        </template>
    </div>
</template>
