<script setup lang="ts">
import VirtualList from 'vue-virtual-sortable'

import { computed, ref, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute } from 'vue-router'
import { useWindowSize } from '@vueuse/core'
import { storeToRefs } from 'pinia'

import { playlistOperations, stringFormatter } from '@/composables/helper'
import { ingestDuration, ingestLabel, ingestPlaylistItem, ingestState } from '@/composables/ingest'
import { randomId } from '@/composables/randomId'
import { DEFAULT_WEB_DURATION, webPlaylistItem } from '@/composables/webPages'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useIngest } from '@/stores/ingest'
import { useMedia } from '@/stores/media'
import { usePlaylist } from '@/stores/playlist'
import { useWebPages } from '@/stores/webPages'
import type { LiveInput } from '@/types/playout_config'

type Section = 'files' | 'web' | 'ingest'

const { t } = useI18n()
const route = useRoute()
const { width } = useWindowSize({ initialWidth: 800 })
const { secToHMS, mediaType } = stringFormatter()
const { processPlaylist, genUID } = playlistOperations()

const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const playlistStore = usePlaylist()
const webPages = useWebPages()
const ingest = useIngest()
const { i } = storeToRefs(useConfig())

const dragGroup = ref({ name: 'dragGroup', pull: 'clone', put: false })

// Files, web pages and live inputs are all scheduled the same way, so each
// kind of media has a tab here, as on the media page.
const section = ref<Section>('files')
const playlistMode = computed(() => configStore.playout.processing.mode === 'playlist')
const canDrag = computed(() => width.value > 739 && playlistMode.value)
const tabs = computed<{ id: Section; icon: string; label: string; title: string; count?: number }[]>(() => [
    { id: 'files', icon: 'bi-folder2', label: t('player.browserFiles'), title: t('player.browserFiles') },
    {
        id: 'web',
        icon: 'bi-globe2',
        label: t('player.browserWeb'),
        title: t('web.title'),
        count: webPages.pages.length,
    },
    {
        id: 'ingest',
        icon: 'bi-broadcast',
        label: t('player.browserLive'),
        title: t('ingest.title'),
        count: ingestItems.value.length,
    },
])

// The list component sorts its model in place; keep the shared stores untouched.
// Rows carry hidden cells, which complete the playlist row while it is dragged.
// The item slot must have the row as its only root node.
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

// Typing narrows the open folder; it does not search other folders.
const query = ref('')
const needle = computed(() => query.value.trim().toLowerCase())
const folders = computed(() =>
    mediaStore.folderTree.folders.filter((folder) => folder.name.toLowerCase().includes(needle.value)),
)
const fileItems = ref<typeof mediaStore.folderTree.files>([])

watch(
    [() => mediaStore.folderTree.files, needle],
    ([files, text]) => {
        fileItems.value = files.filter((file) => file.name.toLowerCase().includes(text))
    },
    { immediate: true },
)

const folderEmpty = computed(
    () => mediaStore.folderTree.folders.length === 0 && mediaStore.folderTree.files.length === 0,
)
const noMatch = computed(() => !folderEmpty.value && folders.value.length === 0 && fileItems.value.length === 0)
const parentCrumb = computed(() => mediaStore.crumbs[mediaStore.crumbs.length - 2])

async function loadWebPages() {
    try {
        await webPages.load(configStore.channels[configStore.i]?.id)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

function openFolder(path: string) {
    query.value = ''
    section.value = 'files'
    mediaStore.getTree(path)
}

function hostOf(url: string) {
    try {
        return new URL(url).host
    } catch {
        return url
    }
}

// Dragging needs a steady hand and a wide screen. A button adds the same
// entry to the end of the playlist with one click.
function append(item: PlaylistItem) {
    playlistStore.playlist.push(item)
    processPlaylist(playlistStore.listDate, playlistStore.playlist, false)
    indexStore.msgAlert('success', t('player.browserAdded'), 1)
}

function addFile(file: { name: string; duration: number }) {
    const storagePath = configStore.channels[configStore.i]?.storage
    const source = `${storagePath}/${mediaStore.folderTree.source}/${file.name}`.replace(/\/[/]+/g, '/')

    append({
        uid: genUID(),
        begin: 0,
        source,
        in: 0,
        out: file.duration || 10,
        duration: file.duration || 10,
        ad: false,
    })
}

function addWebPage(page: WebPage) {
    append(webPlaylistItem(page, DEFAULT_WEB_DURATION, randomId()))
}

function addIngest(input: LiveInput) {
    append(ingestPlaylistItem(input, ingestDuration(input), randomId()))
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
    query.value = ''
    section.value = 'files'
    mediaStore.getTree('')
    loadWebPages()
})
</script>
<template>
    <div class="relative flex h-full flex-col">
        <div v-if="mediaStore.isLoading" class="h-full w-full absolute z-10 flex justify-center bg-base-100/70">
            <span class="loading loading-spinner loading-lg" />
        </div>

        <div class="shrink-0 border-b border-base-content/30 bg-base-100">
            <!-- The pane is narrow: three equal tabs with short labels that never wrap. -->
            <div v-if="playlistMode" role="tablist" class="flex" :aria-label="t('button.media')">
                <button
                    v-for="tab in tabs"
                    :key="tab.id"
                    role="tab"
                    class="flex min-w-0 flex-1 cursor-pointer items-center justify-center gap-1.5 border-b-2 px-1.5 py-2 text-sm transition-colors"
                    :class="
                        section === tab.id
                            ? 'border-accent font-bold text-base-content'
                            : 'border-transparent text-base-content/70 hover:bg-base-200 hover:text-base-content'
                    "
                    :aria-selected="section === tab.id"
                    :title="tab.title"
                    @click="section = tab.id"
                >
                    <i class="shrink-0" :class="tab.icon" aria-hidden="true" />
                    <span class="truncate">{{ tab.label }}</span>
                    <span v-if="tab.count !== undefined" class="badge badge-xs badge-ghost shrink-0">
                        {{ tab.count }}
                    </span>
                </button>
            </div>

            <template v-if="section === 'files'">
                <div class="flex items-center gap-1 px-1.5 pt-1.5">
                    <button
                        type="button"
                        class="btn btn-ghost btn-xs btn-square shrink-0"
                        :disabled="!parentCrumb"
                        :title="t('player.browserUp')"
                        :aria-label="t('player.browserUp')"
                        @click="parentCrumb && openFolder(parentCrumb.path)"
                    >
                        <i class="bi-arrow-90deg-up" aria-hidden="true" />
                    </button>
                    <nav class="breadcrumbs min-w-0 flex-1 py-0 text-xs" :aria-label="t('media.folder')">
                        <ul>
                            <li v-for="(crumb, index) in mediaStore.crumbs" :key="index">
                                <button
                                    v-if="index < mediaStore.crumbs.length - 1"
                                    class="cursor-pointer text-base-content/70 hover:underline"
                                    @click="openFolder(crumb.path)"
                                >
                                    {{ crumb.text }}
                                </button>
                                <span v-else class="font-bold" aria-current="location">{{ crumb.text }}</span>
                            </li>
                        </ul>
                    </nav>
                </div>
                <label class="input input-xs m-1.5 flex w-auto items-center gap-1.5">
                    <i class="bi-search text-base-content/60" aria-hidden="true" />
                    <input
                        v-model="query"
                        type="search"
                        class="min-w-0 grow"
                        :placeholder="t('player.browserFilter')"
                        :aria-label="t('player.browserFilter')"
                    />
                </label>
            </template>
        </div>

        <div class="min-h-0 w-full flex-1">
            <template v-if="section === 'ingest'">
                <div v-if="ingestItems.length === 0" class="flex flex-col items-center gap-2 p-6 text-center">
                    <i class="bi-broadcast text-4xl text-base-content/30" aria-hidden="true" />
                    <p class="text-sm text-base-content/70">{{ t('ingest.none') }}</p>
                    <RouterLink
                        class="btn btn-sm"
                        :to="{ name: 'media', params: route.params, query: { section: 'ingest' } }"
                    >
                        <i class="bi-box-arrow-up-right" aria-hidden="true" />
                        {{ t('player.browserManage') }}
                    </RouterLink>
                </div>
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
                            class="media-row group grid grid-cols-[30px_minmax(0,1fr)_auto_62px] items-center border-b border-base-content/20 py-1 even:bg-base-200 hover:bg-primary/10"
                            :title="ingestLabel(item)"
                        >
                            <div class="px-2">
                                <i class="bi-broadcast" aria-hidden="true" />
                            </div>
                            <div class="flex min-w-0 items-center gap-1.5" :class="{ 'handle cursor-grab': canDrag }">
                                <span class="truncate">{{ ingestLabel(item) }}</span>
                                <span class="badge badge-xs badge-ghost shrink-0 uppercase">{{ item.backend }}</span>
                            </div>
                            <div class="flex items-center px-1">
                                <button
                                    v-if="playlistMode"
                                    type="button"
                                    class="btn btn-ghost btn-xs btn-square"
                                    :title="t('player.browserAdd')"
                                    :aria-label="`${t('player.browserAdd')}: ${ingestLabel(item)}`"
                                    @click="addIngest(item)"
                                >
                                    <i class="bi-plus-lg" aria-hidden="true" />
                                </button>
                            </div>
                            <div class="text-nowrap tabular-nums">{{ secToHMS(ingestDuration(item)) }}</div>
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
                <div v-if="webPageItems.length === 0" class="flex flex-col items-center gap-2 p-6 text-center">
                    <i class="bi-globe2 text-4xl text-base-content/30" aria-hidden="true" />
                    <p class="text-sm text-base-content/70">{{ t('web.noPages') }}</p>
                    <RouterLink
                        class="btn btn-sm"
                        :to="{ name: 'media', params: route.params, query: { section: 'web' } }"
                    >
                        <i class="bi-box-arrow-up-right" aria-hidden="true" />
                        {{ t('player.browserManage') }}
                    </RouterLink>
                </div>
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
                            class="media-row group grid grid-cols-[30px_minmax(0,1fr)_auto_62px] items-center border-b border-base-content/20 py-1 even:bg-base-200 hover:bg-primary/10"
                            :title="item.url"
                        >
                            <div class="px-2">
                                <i class="bi-globe2" aria-hidden="true" />
                            </div>
                            <div class="flex min-w-0 items-baseline gap-1.5" :class="{ 'handle cursor-grab': canDrag }">
                                <span class="truncate">{{ item.name }}</span>
                                <span class="hidden truncate text-xs text-base-content/60 xl:inline">
                                    {{ hostOf(item.url) }}
                                </span>
                            </div>
                            <div class="flex items-center px-1">
                                <button
                                    v-if="playlistMode"
                                    type="button"
                                    class="btn btn-ghost btn-xs btn-square"
                                    :title="t('player.browserAdd')"
                                    :aria-label="`${t('player.browserAdd')}: ${item.name}`"
                                    @click="addWebPage(item)"
                                >
                                    <i class="bi-plus-lg" aria-hidden="true" />
                                </button>
                            </div>
                            <div class="text-nowrap tabular-nums">{{ secToHMS(DEFAULT_WEB_DURATION) }}</div>
                            <div class="hidden">00:00:00</div>
                            <div class="hidden">{{ secToHMS(DEFAULT_WEB_DURATION) }}</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                            <div class="hidden">&nbsp;</div>
                        </li>
                    </template>
                </VirtualList>
            </template>
            <template v-else>
                <div v-if="folderEmpty" class="flex flex-col items-center gap-2 p-6 text-center">
                    <i class="bi-folder2-open text-4xl text-base-content/30" aria-hidden="true" />
                    <p class="text-sm text-base-content/70">{{ t('player.browserEmptyFolder') }}</p>
                    <RouterLink class="btn btn-sm" :to="{ name: 'media', params: route.params }">
                        <i class="bi-upload" aria-hidden="true" />
                        {{ t('media.upload') }}
                    </RouterLink>
                </div>
                <div v-else-if="noMatch" class="flex flex-col items-center gap-2 p-6 text-center" role="status">
                    <i class="bi-search text-4xl text-base-content/30" aria-hidden="true" />
                    <p class="text-sm text-base-content/70">{{ t('player.browserNoMatch', { query }) }}</p>
                    <button type="button" class="btn btn-sm" @click="query = ''">
                        {{ t('player.browserClearFilter') }}
                    </button>
                </div>
                <VirtualList
                    v-else
                    id="mediaList"
                    v-model="fileItems"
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
                        <ul class="list-none text-sm">
                            <li v-for="folder in folders" :key="folder.uid" class="border-b border-base-content/20">
                                <button
                                    type="button"
                                    class="grid w-full cursor-pointer grid-cols-[30px_minmax(0,1fr)_24px] items-center py-1.5 text-left hover:bg-primary/10"
                                    :title="folder.name"
                                    @click="openFolder(`/${mediaStore.folderTree.source}/${folder.name}`)"
                                >
                                    <span class="px-2"
                                        ><i class="bi-folder-fill text-warning" aria-hidden="true"
                                    /></span>
                                    <span class="truncate pe-1 font-semibold">{{ folder.name }}</span>
                                    <i class="bi-chevron-right text-xs text-base-content/50" aria-hidden="true" />
                                </button>
                            </li>
                        </ul>
                    </template>
                    <template #item="{ item, index }">
                        <li
                            :id="`file-${index}`"
                            :key="item.name"
                            class="media-row group grid grid-cols-[30px_minmax(0,1fr)_auto_62px] items-center border-b border-base-content/20 py-1 even:bg-base-200 hover:bg-primary/10"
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
                            <div class="flex items-center px-1">
                                <button
                                    type="button"
                                    class="btn btn-ghost btn-xs btn-square"
                                    :title="t('media.preview')"
                                    :aria-label="`${t('media.preview')}: ${item.name}`"
                                    @click="preview(item.name)"
                                >
                                    <i class="bi-play-fill" aria-hidden="true" />
                                </button>
                                <button
                                    v-if="playlistMode"
                                    type="button"
                                    class="btn btn-ghost btn-xs btn-square"
                                    :title="t('player.browserAdd')"
                                    :aria-label="`${t('player.browserAdd')}: ${item.name}`"
                                    @click="addFile(item)"
                                >
                                    <i class="bi-plus-lg" aria-hidden="true" />
                                </button>
                            </div>
                            <div class="text-nowrap tabular-nums">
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
            </template>
        </div>

        <p
            v-if="playlistMode"
            class="shrink-0 truncate border-t border-base-content/20 bg-base-100 px-2 py-1 text-xs text-base-content/70"
        >
            <i class="bi-info-circle me-1" aria-hidden="true" />
            {{ t(canDrag ? 'player.browserHint' : 'player.browserHintClick') }}
        </p>
    </div>
</template>
