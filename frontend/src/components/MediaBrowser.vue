<script setup lang="ts">
import VirtualList from 'vue-virtual-sortable'

import { computed, ref, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useWindowSize } from '@vueuse/core'
import { storeToRefs } from 'pinia'

import { stringFormatter } from '@/composables/helper'
import { ingestDuration, ingestLabel, ingestState } from '@/composables/ingest'
import { DEFAULT_WEB_DURATION } from '@/composables/webPages'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useIngest } from '@/stores/ingest'
import { useMedia } from '@/stores/media'
import { useWebPages } from '@/stores/webPages'
import type { LiveInput } from '@/types/playout_config'

const { t } = useI18n()
const { width } = useWindowSize({ initialWidth: 800 })
const { secToHMS, mediaType } = stringFormatter()

const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const webPages = useWebPages()
const ingest = useIngest()
const { i } = storeToRefs(useConfig())

const dragGroup = ref({ name: 'dragGroup', pull: 'clone', put: false })

// Web pages and live inputs are scheduled like files, so they are browsed and
// dragged from here too.
const section = ref<'files' | 'web' | 'ingest'>('files')
const otherMedia = computed(() => [
    { id: 'web' as const, icon: 'bi-globe2', label: t('web.title'), count: webPages.pages.length },
    { id: 'ingest' as const, icon: 'bi-broadcast', label: t('ingest.title'), count: ingest.inputs.length },
])
const playlistMode = computed(() => configStore.playout.processing.mode === 'playlist')
const canDrag = computed(() => width.value > 739 && playlistMode.value)
// The list component sorts its model in place; keep the shared store untouched.
// Its rows carry hidden cells like file rows, which complete the playlist row
// while it is dragged. The item slot must have the row as its only root node.
const webPageItems = ref<WebPage[]>([])

watch(
    () => webPages.pages,
    (pages) => {
        webPageItems.value = [...pages]
    },
    { immediate: true },
)

// A link that has expired cannot go on air any more, so it is not offered.
const ingestItems = ref<LiveInput[]>([])

watch(
    () => ingest.inputs,
    (inputs) => {
        ingestItems.value = inputs.filter((input) => ingestState(input) !== 'expired')
    },
    { immediate: true },
)

async function loadWebPages() {
    try {
        await webPages.load(configStore.channels[configStore.i]?.id)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

function openFolder(path: string) {
    section.value = 'files'
    mediaStore.getTree(path)
}

defineProps({
    preview: {
        type: Function,
        default() {
            return ''
        },
    },
})

onMounted(async () => {
    loadWebPages()

    if (!mediaStore.folderTree.parent || !mediaStore.currentPath) {
        await mediaStore.getTree('')
    }
})

watch([i], () => {
    section.value = 'files'
    mediaStore.getTree('')
    loadWebPages()
})
</script>
<template>
    <div class="h-full">
        <div v-if="mediaStore.isLoading" class="h-full w-full absolute z-10 flex justify-center bg-base-100/70">
            <span class="loading loading-spinner loading-lg" />
        </div>
        <div class="bg-base-100 border-b border-base-content/30">
            <nav v-if="section !== 'files'" class="breadcrumbs px-2 py-1.5">
                <ul>
                    <li>
                        <button class="flex items-center" @click="openFolder(mediaStore.currentPath)">
                            <i class="bi-folder-fill me-1" aria-hidden="true" />
                            <span class="text-xs font-bold text-base-content/60 leading-tight">
                                {{ mediaStore.crumbs[mediaStore.crumbs.length - 1]?.text ?? '' }}
                            </span>
                        </button>
                    </li>
                    <li>
                        <div class="flex items-center">
                            <i
                                class="me-1"
                                :class="section === 'web' ? 'bi-globe2' : 'bi-broadcast'"
                                aria-hidden="true"
                            />
                            <span class="text-xs font-bold text-base-content/60">
                                {{ t(section === 'web' ? 'web.title' : 'ingest.title') }}
                            </span>
                        </div>
                    </li>
                </ul>
            </nav>
            <div v-else-if="mediaStore.folderTree.parent && mediaStore.crumbs">
                <nav class="breadcrumbs px-2 py-1.5">
                    <ul>
                        <li v-for="(crumb, index) in mediaStore.crumbs" :key="index">
                            <button
                                v-if="mediaStore.crumbs.length > 1 && mediaStore.crumbs.length - 1 > index"
                                class="flex items-center"
                                @click="openFolder(crumb.path)"
                            >
                                <i class="bi-folder-fill me-1" />
                                <span class="text-xs font-bold text-base-content/60 leading-tight">
                                    {{ crumb.text }}
                                </span>
                            </button>
                            <div v-else class="flex items-center">
                                <i class="bi-folder-fill me-1" />
                                <span class="text-xs font-bold text-base-content/60">{{ crumb.text }}</span>
                            </div>
                        </li>
                    </ul>
                </nav>
            </div>
        </div>

        <div class="w-full h-[calc(100%-40px)]">
            <template v-if="section === 'ingest'">
                <p v-if="ingestItems.length === 0" class="p-4 text-sm text-base-content/70">
                    {{ t('ingest.none') }}
                </p>
                <VirtualList
                    v-else
                    id="ingestList"
                    v-model="ingestItems"
                    class="w-full h-full"
                    :handle="'.handle'"
                    :group="dragGroup"
                    :data-key="'id'"
                    ghost-class="sortable-ghost"
                    wrap-tag="ul"
                    wrap-class="list-none text-sm"
                    chosen-class="cursor-grabbing"
                    placeholder-class="media-placeholder"
                    :animation="50"
                    :sortable="false"
                >
                    <template #item="{ item, index }">
                        <li
                            :id="`ingest-${index}`"
                            :key="item.id"
                            class="grid grid-cols-[30px_minmax(0,1fr)_32px_62px] border-b border-base-content/20 py-1.5 items-center even:bg-base-200"
                            :title="ingestLabel(item)"
                        >
                            <div class="px-2">
                                <i class="bi-broadcast" aria-hidden="true" />
                            </div>
                            <div class="truncate" :class="{ 'handle cursor-grab': canDrag }">
                                {{ ingestLabel(item) }}
                            </div>
                            <div />
                            <div class="text-nowrap">{{ secToHMS(ingestDuration(item)) }}</div>
                            <div class="hidden">00:00:00</div>
                            <div class="hidden">{{ secToHMS(ingestDuration(item)) }}</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                        </li>
                    </template>
                </VirtualList>
            </template>
            <template v-else-if="section === 'web'">
                <p v-if="webPageItems.length === 0" class="p-4 text-sm text-base-content/70">
                    {{ t('web.noPages') }}
                </p>
                <VirtualList
                    v-else
                    id="webPageList"
                    v-model="webPageItems"
                    class="w-full h-full"
                    :handle="'.handle'"
                    :group="dragGroup"
                    :data-key="'id'"
                    ghost-class="sortable-ghost"
                    wrap-tag="ul"
                    wrap-class="list-none text-sm"
                    chosen-class="cursor-grabbing"
                    placeholder-class="media-placeholder"
                    :animation="50"
                    :sortable="false"
                >
                    <template #item="{ item, index }">
                        <li
                            :id="`web-page-${index}`"
                            :key="item.id"
                            class="grid grid-cols-[30px_minmax(0,1fr)_32px_62px] border-b border-base-content/20 py-1.5 items-center even:bg-base-200"
                            :title="item.url"
                        >
                            <div class="px-2">
                                <i class="bi-globe2" aria-hidden="true" />
                            </div>
                            <div class="truncate" :class="{ 'handle cursor-grab': canDrag }">
                                {{ item.name }}
                            </div>
                            <div />
                            <div class="text-nowrap">{{ secToHMS(DEFAULT_WEB_DURATION) }}</div>
                            <div class="hidden">00:00:00</div>
                            <div class="hidden">{{ secToHMS(DEFAULT_WEB_DURATION) }}</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                        </li>
                    </template>
                </VirtualList>
            </template>
            <VirtualList
                v-else-if="
                    playlistMode || mediaStore.folderTree.files.length > 0 || mediaStore.folderTree.folders.length > 0
                "
                id="mediaList"
                v-model="mediaStore.folderTree.files"
                class="w-full h-full"
                :handle="'.handle'"
                :group="dragGroup"
                :data-key="'name'"
                ghost-class="sortable-ghost"
                wrap-tag="ul"
                wrap-class="list-none text-sm"
                chosen-class="cursor-grabbing"
                placeholder-class="media-placeholder"
                :animation="50"
                :sortable="false"
            >
                <template #header>
                    <template v-if="playlistMode">
                        <button
                            v-for="media in otherMedia"
                            :key="media.id"
                            class="grid w-full cursor-pointer grid-cols-[30px_minmax(0,1fr)_auto] items-center border-b border-base-content/20 py-1.5 text-left text-sm hover:bg-base-200"
                            @click="section = media.id"
                        >
                            <span class="px-2"><i :class="media.icon" aria-hidden="true" /></span>
                            <span class="truncate">{{ media.label }}</span>
                            <span class="badge badge-sm badge-ghost me-2">{{ media.count }}</span>
                        </button>
                    </template>
                    <ul class="border-b border-base-content/20 list-none text-sm">
                        <li
                            v-for="folder in mediaStore.folderTree.folders"
                            :key="folder.uid"
                            class="grid grid-cols-[30px_minmax(0,1fr)] even:bg-base-200 py-1.5 items-center cursor-pointer"
                            :title="folder.name"
                            @click="openFolder(`/${mediaStore.folderTree.source}/${folder.name}`)"
                        >
                            <div class="px-2">
                                <i class="bi-folder-fill" />
                            </div>
                            <div class="truncate pe-1">
                                {{ folder.name }}
                            </div>
                        </li>
                    </ul>
                </template>
                <template #item="{ item, index }">
                    <li
                        :id="`file-${index}`"
                        :key="item.name"
                        class="grid grid-cols-[30px_minmax(0,1fr)_32px_62px] border-b border-base-content/20 py-1.5 items-center"
                        :class="mediaStore.folderTree.folders.length % 2 === 0 ? 'even:bg-base-200' : 'odd:bg-base-200'"
                        :title="item.name"
                    >
                        <div class="px-2" :class="{ timeHidden: configStore.playout.playlist.infinit }">
                            <i v-if="mediaType(item.name) === 'audio'" class="bi-music-note-beamed" />
                            <i v-else-if="mediaType(item.name) === 'video'" class="bi-film" />
                            <i v-else-if="mediaType(item.name) === 'image'" class="bi-file-earmark-image" />
                            <i v-else class="bi-file-binary" />
                        </div>
                        <div class="truncate" :class="{ 'handle cursor-grab': canDrag }">
                            {{ item.name }}
                        </div>
                        <div class="text-center leading-3">
                            <button class="cursor-pointer" @click="preview(item.name)">
                                <i class="bi-play-fill" />
                            </button>
                        </div>
                        <div class="text-nowrap">
                            {{ secToHMS(item.duration) }}
                        </div>
                        <div class="hidden">00:00:00</div>
                        <div class="hidden">{{ secToHMS(item.duration) }}</div>
                        <div class="hidden">&nbsp;</div>
                        <div class="hidden">&nbsp;</div>
                        <div class="hidden">&nbsp;</div>
                    </li>
                </template>
            </VirtualList>
        </div>
    </div>
</template>
