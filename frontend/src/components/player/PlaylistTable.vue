<script setup lang="ts">
import VirtualList from 'vue-virtual-sortable'

import { computed, ref, nextTick, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useWindowSize } from '@vueuse/core'
import { storeToRefs } from 'pinia'

import { stringFormatter, playlistOperations } from '@/composables/helper'
import { randomId } from '@/composables/randomId'
import { formatLength } from '@/composables/scheduleCalendar'
import { CLIP_FIELDS, clipKind } from '@/composables/clipKind'
import { ingestDuration, ingestId, ingestPlaylistItem, isIngestSource } from '@/composables/ingest'
import { DEFAULT_WEB_DURATION, isWebSource, webPlaylistItem } from '@/composables/webPages'
import { useConfig } from '@/stores/config'
import { useIngest } from '@/stores/ingest'
import { useMedia } from '@/stores/media'
import { usePlaylist } from '@/stores/playlist'
import type { LiveInput } from '@/types/playout_config'

const { t } = useI18n()
const { width } = useWindowSize({ initialWidth: 800 })
const configStore = useConfig()
const mediaStore = useMedia()
const playlistStore = usePlaylist()
const { secToHMS, filename } = stringFormatter()
const { processPlaylist, genUID } = playlistOperations()

const playlistContainer = ref()
const sortContainer = ref()
const { currentIndex, listId, playoutIsRunning, scrollToItem } = storeToRefs(usePlaylist())

const scrollPending = ref(false)
const activeRowIndex = computed(() => {
    // The filler of a paused channel and a live input are no row of the playlist.
    if (playlistStore.paused || playlistStore.ingestRuns) return -1

    // Only the playlist that is on air has a clip that is playing.
    return playlistStore.isOnAir ? currentIndex.value : -1
})

// The schedule and playlist arrive independently. Scroll once both identify the row,
// then leave manual scrolling alone as the countdown advances to subsequent clips.
watch(
    [activeRowIndex, () => playlistStore.isLoading, sortContainer, scrollPending],
    async () => {
        if (!scrollPending.value || playlistStore.isLoading || activeRowIndex.value < 0) return
        await nextTick()
        if (!scrollPending.value || playlistStore.isLoading || activeRowIndex.value < 0 || !sortContainer.value) return
        scrollTo(activeRowIndex.value)
        scrollPending.value = false
    },
    { flush: 'post' },
)

const dragGroup = ref({ name: 'dragGroup', pull: true, put: true })
const ingestStore = useIngest()

/**
 * A playlist entry names its live input by id. A live input that was deleted
 * and created again has a new id, and the entry would only show the filler.
 */
function ingestMissing(source: string) {
    const id = ingestId(source)

    return id === undefined || !ingestStore.inputs.some((input) => input.id === id)
}

const rowGrid =
    'grid-cols-[85px_minmax(0,1fr)_85px_85px] 2md:grid-cols-[85px_minmax(0,1fr)_85px_85px_85px_85px_85px_85px_85px]'

defineProps({
    editItem: {
        type: Function,
        default() {
            return ''
        },
    },
    preview: {
        type: Function,
        default() {
            return ''
        },
    },
})

watch([playoutIsRunning, scrollToItem, listId], () => {
    if (playoutIsRunning.value || scrollToItem.value) {
        scrollPending.value = true
        scrollToItem.value = false
    }
})

watch(listId, async () => {
    if (activeRowIndex.value >= 0) return

    await nextTick()
    scrollTo(0)
})

function scrollTo(index: number) {
    sortContainer.value?.scrollToIndex(index)
}

function addBG(item: any) {
    if (item.event?.target) {
        item.event?.target.classList.add('!bg-fuchsia-900/30')
    } else {
        item.classList?.add('!bg-fuchsia-900/30')
    }
}

function removeBG(item: any) {
    setTimeout(() => {
        item.classList?.remove('!bg-fuchsia-900/30')
    }, 1000)
}

function dropItem(event: any) {
    const nIndex = event.newIndex

    const fromList = event.event.from.id

    if (fromList === 'webPageList' || fromList === 'ingestList') {
        const item =
            fromList === 'ingestList'
                ? ingestPlaylistItem(event.item as LiveInput, ingestDuration(event.item as LiveInput), randomId())
                : webPlaylistItem(event.item as WebPage, DEFAULT_WEB_DURATION, randomId())

        playlistStore.playlist[nIndex] = item

        nextTick(() => {
            const newNode = document.getElementById(item.uid)
            addBG(newNode)
            removeBG(newNode)
        })
    } else if (fromList === 'mediaList') {
        const media = event.item
        const storagePath = configStore.channels[configStore.i]?.storage
        const sourcePath = `${storagePath}/${mediaStore.folderTree.source}/${media.name}`.replace(/\/[/]+/g, '/')
        const uid = genUID()

        const mediaObject = {
            uid,
            begin: 0,
            source: sourcePath,
            in: 0,
            out: media.duration || 10,
            duration: media.duration || 10,
            ad: false,
        }

        playlistStore.playlist[nIndex] = mediaObject

        nextTick(() => {
            const newNode = document.getElementById(uid)
            addBG(newNode)
            removeBG(newNode)
        })
    }

    processPlaylist(playlistStore.playlist, false)

    nextTick(() => {
        removeBG(event.event.node)

        if (nIndex > playlistStore.playlist.length - 4) {
            sortContainer.value.scrollToBottom()
        }
    })
}

function deletePlaylistItem(index: number) {
    playlistStore.playlist.splice(index, 1)

    processPlaylist(playlistStore.playlist, false)
}
</script>
<style>
#sort-container .timeHidden {
    display: none !important;
}

/*
    format dragging elements
*/
.media-placeholder,
.sortable-ghost {
    background-color: #701a754b !important;
    min-height: 37px !important;
    height: 37px !important;
}

#playlist-container .media-placeholder div:nth-child(1)::after {
    content: '00:00:00';
    padding-left: 4px;
}

#playlist-container .media-placeholder div:nth-child(1) i {
    display: none;
}

#playlist-container .media-placeholder div:nth-child(4),
#playlist-container .media-placeholder div:nth-child(5),
#playlist-container .media-placeholder div:nth-child(6) {
    padding-left: 18px;
}

#playlist-container .media-placeholder {
    grid-template-columns: 85px minmax(0, 1fr) 85px 85px;
}

@media (max-width: 875px) {
    #playlist-container .media-placeholder div:nth-child(4) {
        display: none;
    }
}

@media (min-width: 876px) {
    #playlist-container .media-placeholder {
        grid-template-columns: 85px minmax(0, 1fr) 85px 85px 85px 85px 85px 85px 85px;
    }

    #playlist-container .media-placeholder div {
        display: block;
    }
}
</style>
<template>
    <div class="relative w-full h-full bg-base-300! rounded-e">
        <div v-if="playlistStore.isLoading" class="w-full h-full absolute z-2 flex justify-center bg-base-100/70">
            <span class="loading loading-spinner loading-lg" />
        </div>

        <div
            class="grid bg-base-100 border-b border-base-content/30 rounded-tr-lg py-2 text-sm font-bold text-base-content/70"
            :class="rowGrid"
        >
            <div class="px-3">
                {{ t('player.position') }}
            </div>
            <div>
                {{ t('player.file') }}
            </div>
            <div class="px-2 text-center">
                {{ t('player.play') }}
            </div>
            <div class="px-2 hidden 2md:block text-center">
                {{ t('player.airtime') }}
            </div>
            <div class="px-2 hidden 2md:block text-center">
                {{ t('player.in') }}
            </div>
            <div class="px-2 hidden 2md:block text-center">
                {{ t('player.out') }}
            </div>
            <div class="px-2 hidden 2md:block text-center">
                {{ t('player.ad') }}
            </div>
            <div class="px-2 text-center">
                {{ t('player.edit') }}
            </div>
            <div class="px-2 hidden 2md:block text-center">
                {{ t('player.delete') }}
            </div>
        </div>

        <div id="playlist-container" ref="playlistContainer" class="h-[calc(100%-35px)]">
            <VirtualList
                id="sort-container"
                ref="sortContainer"
                v-model="playlistStore.playlist"
                :group="dragGroup"
                class="h-full"
                :handle="'.handle'"
                :data-key="'uid'"
                chosen-class="cursor-grabbing"
                ghost-class="sortable-ghost"
                placeholder-class="sortable-ghost"
                wrap-tag="ul"
                wrap-class="relative list-none text-sm"
                :tableMode="false"
                :animation="100"
                @drop="dropItem"
                @drag="addBG"
            >
                <template #header>
                    <div v-if="playlistStore.playlist.length === 0" class="is-empty relative">
                        <div class="absolute text-8xl text-base-content/40 text-center w-full mt-10">
                            <i class="bi-box-arrow-in-down" />
                        </div>
                    </div>
                </template>
                <template #item="{ item, index }">
                    <li
                        :id="item.uid"
                        :key="item.uid"
                        class="grid odd:bg-base-200 border-b border-base-content/20 duration-500 transition-colors py-2"
                        :class="[
                            rowGrid,
                            {
                                'bg-lime-500/30!': index === activeRowIndex,
                                'text-base-content/60': item.ad,
                            },
                        ]"
                    >
                        <div class="px-3 text-left">
                            {{ formatLength(item.begin) }}
                        </div>
                        <div
                            class="flex min-w-0 items-center gap-1 text-left truncate"
                            :class="{ 'handle cursor-grab': width > 768 }"
                        >
                            <i
                                v-if="isWebSource(item.source)"
                                class="bi-globe2 shrink-0"
                                :title="t('web.page')"
                                :aria-label="t('web.page')"
                            />
                            <i
                                v-else-if="isIngestSource(item.source) && ingestMissing(item.source)"
                                class="bi-exclamation-triangle-fill shrink-0 text-warning"
                                :title="t('ingest.missing')"
                                :aria-label="t('ingest.missing')"
                            />
                            <i
                                v-else-if="isIngestSource(item.source)"
                                class="bi-broadcast shrink-0"
                                :title="t('ingest.one')"
                                :aria-label="t('ingest.one')"
                            />
                            <span class="truncate" :title="item.title || filename(item.source)">
                                {{ item.title || filename(item.source) }}
                            </span>
                            <i
                                v-if="item.audio"
                                class="bi-music-note-beamed shrink-0"
                                :title="`${t('player.audio')}: ${filename(item.audio)}`"
                            />
                        </div>
                        <div class="text-center hover:text-base-content/70">
                            <!-- Web pages and live inputs only have a picture while on air. -->
                            <button
                                v-if="CLIP_FIELDS[clipKind(item.source)].inPoint"
                                type="button"
                                class="cursor-pointer"
                                :title="t('media.preview')"
                                :aria-label="`${t('media.preview')}: ${item.title || filename(item.source)}`"
                                @click="preview(item.source)"
                            >
                                <i class="bi-play-fill" aria-hidden="true" />
                            </button>
                            <span v-else class="text-base-content/30" :title="t('player.noPreview')">
                                <i class="bi-play-fill" aria-hidden="true" />
                            </span>
                        </div>
                        <div
                            class="text-center hidden 2md:block"
                            :title="t('player.fileDuration', { duration: secToHMS(item.duration) })"
                        >
                            {{ secToHMS(Math.max(0, item.out - item.in)) }}
                        </div>
                        <template v-if="CLIP_FIELDS[clipKind(item.source)].inPoint">
                            <div class="text-center hidden 2md:block">
                                {{ secToHMS(item.in) }}
                            </div>
                            <div class="text-center hidden 2md:block">
                                {{ secToHMS(item.out) }}
                            </div>
                        </template>
                        <template v-else>
                            <div class="text-center hidden 2md:block text-base-content/40">—</div>
                            <div class="text-center hidden 2md:block text-base-content/40">—</div>
                        </template>
                        <div class="text-center hidden 2md:block leading-3">
                            <input v-model="item.ad" class="checkbox checkbox-xs rounded" type="checkbox" />
                        </div>
                        <div class="text-center hover:text-base-content/70">
                            <button
                                type="button"
                                class="cursor-pointer"
                                :title="t('player.editClip')"
                                :aria-label="`${t('player.editClip')}: ${item.title || filename(item.source)}`"
                                @click="editItem(index)"
                            >
                                <i class="bi-pencil-square" />
                            </button>
                        </div>
                        <div
                            class="text-center hidden 2md:block justify-center text-base-content/80 hover:text-base-content/60"
                        >
                            <button
                                type="button"
                                class="cursor-pointer"
                                :title="t('player.deleteClip')"
                                :aria-label="`${t('player.deleteClip')}: ${item.title || filename(item.source)}`"
                                @click="deletePlaylistItem(index)"
                            >
                                <i class="bi-x-circle-fill" />
                            </button>
                        </div>
                    </li>
                </template>
            </VirtualList>
        </div>
    </div>
</template>
