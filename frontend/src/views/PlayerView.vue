<script setup lang="ts">
// @ts-ignore
import { Splitpanes, Pane } from 'splitpanes'

import { computed, ref, onBeforeUnmount, onMounted, watch } from 'vue'
import { cloneDeep } from 'es-toolkit/object'
import { useI18n } from 'vue-i18n'
import { useWindowSize } from '@vueuse/core'
import { useHead } from '@unhead/vue'

import PlayerControl from '@/components/player/PlayerControl.vue'
import MediaBrowser from '@/components/MediaBrowser.vue'
import PlaylistTable from '@/components/player/PlaylistTable.vue'
import PlaylistGraphicsEditor from '@/components/graphics/PlaylistGraphicsEditor.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import FileBrowserModal from '@/components/utils/FileBrowserModal.vue'
import PlaylistGenerator from '@/components/player/PlaylistGenerator.vue'
import VideoPlayer from '@/components/utils/VideoPlayer.vue'
import TimePicker from '@/components/utils/TimePicker.vue'
import PlaylistDialogs from '@/components/schedule/PlaylistDialogs.vue'
import PlaylistHeader from '@/components/schedule/PlaylistHeader.vue'
import PlaylistLibrary from '@/components/schedule/PlaylistLibrary.vue'
import ScheduleCalendar from '@/components/schedule/ScheduleCalendar.vue'
import ScheduleEntryModal from '@/components/schedule/ScheduleEntryModal.vue'

import { authFetch } from '@/composables/authFetch'
import { channelWallClock } from '@/composables/channelTime'
import { splitPoints } from '@/composables/clipSplit'
import { useUnsavedGuard } from '@/composables/useUnsavedGuard'
import { browseChannelPaths } from '@/composables/fileBrowser'
import { stringFormatter, playlistOperations } from '@/composables/helper'
import { createFilePreviewUrl, storagePreviewPath } from '@/composables/fileAccess'
import { randomId } from '@/composables/randomId'
import {
    ingestDuration,
    ingestId,
    ingestLabel,
    ingestPlaylistItem,
    ingestSource,
    ingestState,
    isIngestSource,
} from '@/composables/ingest'
import { WALL_CLOCK, endOfDay, wall } from '@/composables/scheduleCalendar'
import { CLIP_FIELDS, clipKind } from '@/composables/clipKind'
import {
    DEFAULT_WEB_DURATION,
    isWebSource,
    webPageId as webPageOf,
    webPlaylistItem,
    webSource,
} from '@/composables/webPages'
import { useIngest } from '@/stores/ingest'
import { useLibrary, type ScheduleEntryDraft } from '@/stores/library'
import { useWebPages } from '@/stores/webPages'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'
import { useMedia } from '@/stores/media'
import { usePlaylist } from '@/stores/playlist'

const { t } = useI18n()
const { width } = useWindowSize({ initialWidth: 800 })
const { mediaType, secToHMS } = stringFormatter()
const { processPlaylist, genUID } = playlistOperations()

const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const playlistStore = usePlaylist()

const library = useLibrary()

const editId = ref(-1)
const textFile = ref()

const TAB_KEY = 'player-tab'

type Tab = 'schedule' | 'playlists'

function savedTab(): Tab {
    try {
        return localStorage.getItem(TAB_KEY) === 'playlists' ? 'playlists' : 'schedule'
    } catch {
        return 'schedule'
    }
}

const tab = ref<Tab>(savedTab())
const channelId = computed(() => configStore.channels[configStore.i]?.id)
const editedPlaylist = computed(() => library.byId(playlistStore.listId))
const editedLength = computed(() =>
    playlistStore.playlist.reduce((sum, item) => sum + Math.max(0, item.out - item.in), 0),
)

watch(tab, (value) => {
    try {
        localStorage.setItem(TAB_KEY, value)
    } catch {
        // The tab is only remembered where storage is allowed.
    }
})

/** Shows a playlist in the editor, unless edits of another one would be lost. */
async function selectPlaylist(id: number) {
    if (id === playlistStore.listId && id !== 0) return
    if (playlistStore.hasUnsavedChanges && !window.confirm(t('player.leaveUnsaved'))) return

    try {
        await playlistStore.open(id)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

function openInEditor(id: number) {
    tab.value = 'playlists'
    selectPlaylist(id)
}

/** Reads playlists and calendar of the channel and opens a playlist in the editor. */
async function loadLibrary() {
    if (!channelId.value || !configStore.usesCalendar) return

    const sameChannel = library.channel === channelId.value && playlistStore.last_channel === channelId.value

    try {
        await library.load(channelId.value)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
        return
    }

    // Edits that were not saved stay in the editor when the page is opened again.
    if (sameChannel && library.byId(playlistStore.listId)) {
        playlistStore.isLoading = false
        return
    }

    const first = library.byId(playlistStore.onAir?.playlist_id) ?? library.defaultPlaylist ?? library.playlists[0]

    await playlistStore.open(first?.id ?? 0).catch(() => playlistStore.close())
}

onMounted(loadLibrary)
watch([channelId, () => configStore.usesCalendar], loadLibrary)

// The calendar entry that is created or changed in the dialog.
const entryDraft = ref<ScheduleEntryDraft | null>(null)

/** Puts a playlist into the calendar: from now until midnight, or tomorrow afternoon. */
function schedulePlaylist(id: number, now: boolean) {
    const current = channelWallClock(configStore.channelTimezone)
    const start = now ? current : wall(current).add(1, 'day').hour(14).minute(0).second(0).format(WALL_CLOCK)

    entryDraft.value = {
        playlist_id: id,
        start_at: start,
        end_at: now ? endOfDay(current) : wall(start).add(3, 'hour').format(WALL_CLOCK),
        weekdays: [],
        repeat_until: null,
        hard_cut: true,
        start_now: now,
    }
}

const showPreviewModal = ref(false)
const showSourceModal = ref(false)
const showImportModal = ref(false)
const showPlaylistGenerator = ref(false)
const showWebModal = ref(false)

const webPageStore = useWebPages()
const webPages = computed(() => webPageStore.pages)
const webPageId = ref(0)
const webDuration = ref(DEFAULT_WEB_DURATION)

// Narrow screens have no media list to drag from; live inputs are added
// through a dialog there, like web pages.
const showIngestModal = ref(false)
const ingestStore = useIngest()
const ingestInputs = computed(() => ingestStore.inputs.filter((input) => ingestState(input) !== 'expired'))
const ingestInputId = ref(0)
const ingestSlotDuration = ref(0)

function openIngestModal() {
    if (!ingestInputs.value.some((input) => input.id === ingestInputId.value)) {
        ingestInputId.value = ingestInputs.value[0]?.id ?? 0
    }

    selectIngestInput()
    showIngestModal.value = true
}

function selectIngestInput() {
    const input = ingestInputs.value.find((item) => item.id === ingestInputId.value)

    if (input) ingestSlotDuration.value = ingestDuration(input)
}

function addIngestInput(add: boolean) {
    showIngestModal.value = false

    const input = ingestInputs.value.find((item) => item.id === ingestInputId.value)

    if (!add || !input || ingestSlotDuration.value <= 0) return

    playlistStore.playlist.push(ingestPlaylistItem(input, ingestSlotDuration.value, randomId()))
    processPlaylist(playlistStore.playlist, false)
}

const previewName = ref('')
const previewUrl = ref('')
const previewSource = ref<{ src: string; type: string }>()
const isVideo = ref(false)
const splitCount = ref(0)
const splitTimes = ref<SplitTime[]>([])

const newSource = ref({
    begin: 0,
    title: null,
    in: 0,
    out: 0,
    duration: 0,
    ad: false,
    source: '',
    audio: '',
    uid: '',
} as PlaylistItem)

const sourceBrowserField = ref<'source' | 'audio'>()
const inspectingSource = ref(false)
const graphicsValid = ref(true)
const hasGraphics = computed(
    () =>
        newSource.value.graphics != null &&
        (!Array.isArray(newSource.value.graphics) || newSource.value.graphics.length > 0),
)
let sourceInspection: AbortController | undefined
const sourceBrowserPath = computed(() =>
    sourceBrowserField.value ? (newSource.value[sourceBrowserField.value] ?? '') : '',
)

function loadSourcePaths(path: string, initial: boolean, signal: AbortSignal) {
    const channel = configStore.channels[configStore.i]?.id
    if (!channel) throw new Error(t('error.notFound'))
    // Remote sources remain editable as URLs; local browsing starts at storage.
    const source = initial && /^[a-z][a-z0-9+.-]*:\/\//i.test(path) ? '' : path
    return browseChannelPaths(channel, source, initial, signal)
}

async function selectSourcePath(path: string) {
    const field = sourceBrowserField.value
    if (!field) return
    if (field === 'audio') {
        newSource.value.audio = path
        return
    }
    sourceInspection?.abort()
    const controller = new AbortController()
    sourceInspection = controller
    inspectingSource.value = true
    const channel = configStore.channels[configStore.i]?.id
    try {
        const info = await authFetch<{ duration: number }>(`/api/file/${channel}/media-info`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ source: path }),
            signal: controller.signal,
        })
        if (controller.signal.aborted) return
        newSource.value.source = path
        newSource.value.duration = info.duration
        newSource.value.out = info.duration
        newSource.value.in = 0
        splitCount.value = 0
        splitTimes.value = []
    } catch (reason) {
        if (!controller.signal.aborted)
            indexStore.msgAlert('error', reason instanceof Error ? reason.message : String(reason), 4)
    } finally {
        if (sourceInspection === controller) inspectingSource.value = false
    }
}

function cancelSourceInspection() {
    sourceInspection?.abort()
    inspectingSource.value = false
}
onBeforeUnmount(cancelSourceInspection)

// Editing happens in the browser until the playlist is saved. Ask before a
// navigation, a reload or a closed tab discards it.
useUnsavedGuard(
    () => playlistStore.hasUnsavedChanges,
    () => t('player.leaveUnsaved'),
)

watch(
    () => [configStore.channels[configStore.i]?.id, showSourceModal.value],
    () => {
        sourceBrowserField.value = undefined
        cancelSourceInspection()
    },
)

watch(
    () => configStore.channels[configStore.i]?.id,
    () => {
        if (showSourceModal.value) processSource(false)
    },
)

useHead({
    title: computed(() => t('button.player')),
    bodyAttrs: {
        class: computed(() => {
            if (showPlaylistGenerator.value) return 'overflow-hidden'

            return ''
        }),
    },
})

function closeGenerator() {
    showPlaylistGenerator.value = false
}

function closePlayer() {
    showPreviewModal.value = false
    isVideo.value = false
}

function previewBrowserFile(name: string) {
    return setPreviewData(
        storagePreviewPath(name, configStore.channels[configStore.i]?.storage ?? '', mediaStore.folderTree.source),
    )
}

async function openWebModal() {
    try {
        await webPageStore.load(configStore.channels[configStore.i]?.id)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
        return
    }

    if (!webPages.value.some((page) => page.id === webPageId.value)) {
        webPageId.value = webPages.value[0]?.id ?? 0
    }

    showWebModal.value = true
}

function addWebPage(add: boolean) {
    showWebModal.value = false

    const page = webPages.value.find((item) => item.id === webPageId.value)

    if (!add || !page || webDuration.value <= 0) return

    playlistStore.playlist.push(webPlaylistItem(page, webDuration.value, randomId()))
    processPlaylist(playlistStore.playlist, false)
}

async function setPreviewData(path: string) {
    // A web page only exists as a picture while its browser runs on air.
    if (isWebSource(path)) {
        indexStore.msgAlert('warning', t('web.noPreview'), 3)
        return
    }

    // A live input only has a picture while its publisher sends one.
    if (isIngestSource(path)) {
        indexStore.msgAlert('warning', t('ingest.noPreview'), 3)
        return
    }

    const fullPath = storagePreviewPath(path, configStore.channels[configStore.i]?.storage ?? '')

    previewName.value = fullPath.split('/').slice(-1)[0] ?? ''
    showPreviewModal.value = true

    if (path.match(/^http/)) {
        previewUrl.value = path
    } else {
        try {
            previewUrl.value = await createFilePreviewUrl(configStore.channels[configStore.i]?.id, fullPath)
        } catch (error) {
            indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 5)
            return
        }
    }

    const ext = previewName.value.split('.').slice(-1)[0]?.toLowerCase()

    const fileType =
        mediaType(previewName.value) === 'audio'
            ? `audio/${ext}`
            : mediaType(previewName.value) === 'live'
              ? 'application/x-mpegURL'
              : `video/${ext}`

    if (configStore.playout.storage.extensions.includes(`${ext}`)) {
        isVideo.value = true
        previewSource.value = { src: previewUrl.value, type: fileType }
    } else {
        isVideo.value = false
    }
}

function splitClip() {
    splitTimes.value = splitPoints(newSource.value.in, newSource.value.out, splitCount.value).map((val, id) => ({
        id,
        val,
    }))
}

function splitSource(pos: number) {
    for (let i = 0; i < splitTimes.value.length; i++) {
        const source = cloneDeep(newSource.value)
        source.out = splitTimes.value[i]?.val ?? 0

        if (i > 0) {
            source.in = splitTimes.value[i - 1]?.val ?? 0
        }

        if (pos === -1) {
            playlistStore.playlist.push(source)
        } else if (i === 0) {
            playlistStore.playlist[pos] = source
        } else {
            playlistStore.playlist.splice(pos + i, 0, source)
        }
    }

    const source = cloneDeep(newSource.value)
    source.in = splitTimes.value[splitTimes.value.length - 1]?.val ?? source.in

    if (pos === -1) {
        playlistStore.playlist.push(source)
    } else {
        playlistStore.playlist.splice(pos + splitTimes.value.length, 0, source)
    }
}

// Cut points belong to the in and out points they were made for.
watch(
    () => [newSource.value.in, newSource.value.out],
    () => {
        if (splitCount.value > 0) splitClip()
    },
)

// The clip dialog offers what the kind of its source makes use of on air.
const kind = computed(() => clipKind(newSource.value.source))
const fields = computed(() => CLIP_FIELDS[kind.value])
const KIND_ICONS = { file: 'bi-film', web: 'bi-globe2', ingest: 'bi-broadcast', live: 'bi-reception-4' }

/** Time on air of a source without a timeline: its out point, from zero. */
const airtime = computed({
    get: () => Math.max(0, newSource.value.out - newSource.value.in),
    set: (seconds: number) => {
        newSource.value.in = 0
        newSource.value.out = seconds
        newSource.value.duration = seconds
    },
})
const clipWebPage = computed({
    get: () => webPageOf(newSource.value.source) ?? 0,
    set: (id: number) => (newSource.value.source = webSource(id)),
})
const clipIngest = computed({
    get: () => ingestId(newSource.value.source) ?? 0,
    set: (id: number) => (newSource.value.source = ingestSource(id)),
})

/** The source the dialog was opened with, to notice a typed new file. */
const sourceAtOpen = ref('')

/** A local file typed by hand is measured like one picked in the browser. */
function remeasure() {
    const source = newSource.value.source.trim()

    if (kind.value === 'file' && source && source !== sourceAtOpen.value && !source.includes('://')) {
        selectSourcePath(source)
    }

    sourceAtOpen.value = source
}

function openNewClip() {
    sourceAtOpen.value = ''
    showSourceModal.value = true
}

/** Keeps only what the kind of the clip uses, so nothing without effect is stored. */
function keepUsedFields(item: PlaylistItem) {
    const used = CLIP_FIELDS[clipKind(item.source)]

    if (!used.inPoint) {
        const seconds = Math.max(0, item.out - item.in)

        item.in = 0
        item.out = seconds
        item.duration = seconds
    }

    if (!used.audio) item.audio = ''
    if (!used.graphics) delete item.graphics
}

function deleteEditedClip() {
    if (editId.value >= 0) {
        playlistStore.playlist.splice(editId.value, 1)
        processPlaylist(playlistStore.playlist, false)
    }

    processSource(false)
}

function processSource(process: boolean) {
    if (process && inspectingSource.value) return
    if (process && (!graphicsValid.value || (splitCount.value > 0 && hasGraphics.value))) {
        indexStore.msgAlert(
            'error',
            t(!graphicsValid.value ? 'graphicsEditor.fixErrors' : 'graphicsEditor.splitHelp'),
            4,
        )
        return
    }
    cancelSourceInspection()
    showSourceModal.value = false

    if (process) {
        keepUsedFields(newSource.value)

        if (!fields.value.split) splitCount.value = 0

        if (splitCount.value > 0) {
            splitSource(editId.value)
        } else if (editId.value === -1) {
            playlistStore.playlist.push(newSource.value)
        } else {
            playlistStore.playlist[editId.value] = newSource.value
        }

        processPlaylist(playlistStore.playlist, false)
    }

    editId.value = -1
    graphicsValid.value = true
    newSource.value = {
        begin: 0,
        title: '',
        in: 0,
        out: 0,
        duration: 0,
        ad: false,
        source: '',
        audio: '',
        uid: genUID(),
    }

    splitCount.value = 0
    splitTimes.value = []
}

function editPlaylistItem(i: number) {
    const item = playlistStore.playlist[i]
    if (!item) return
    editId.value = i
    // Keep optional/future fields and isolate dialog edits until confirmation.
    newSource.value = cloneDeep(item)
    sourceAtOpen.value = item.source
    graphicsValid.value = true
    showSourceModal.value = true

    // A web page entry offers the other pages to switch to.
    if (isWebSource(item.source) && webPageStore.channel !== channelId.value) {
        webPageStore.load(channelId.value).catch(() => undefined)
    }
}

function onFileChange(evt: any) {
    const files = evt.target.files || evt.dataTransfer.files

    if (!files.length) {
        return
    }

    textFile.value = files
}

async function importPlaylist(imp: boolean) {
    showImportModal.value = false

    if (imp && textFile.value?.[0]) {
        const formData = new FormData()
        formData.append(textFile.value[0].name, textFile.value[0])

        playlistStore.isLoading = true

        try {
            // The clips are added to the editor and stored with the next save.
            const program = await authFetch<PlaylistItem[]>(`/api/library/${channelId.value}/import`, {
                method: 'PUT',
                body: formData,
            })

            playlistStore.playlist.push(...program)
            processPlaylist(playlistStore.playlist, false)
            indexStore.msgAlert('success', t('player.importDone', { count: program.length }, program.length), 2)
        } catch (error) {
            indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
        }
    }

    playlistStore.isLoading = false
    textFile.value = null
}

// Everything the playlist can show is added from one menu.
const addOptions = [
    {
        icon: 'bi-file-earmark-play',
        label: 'player.addFile',
        help: 'player.addFileHelp',
        open: openNewClip,
    },
    { icon: 'bi-globe2', label: 'player.addWeb', help: 'player.addWebHelp', open: openWebModal },
    { icon: 'bi-broadcast', label: 'player.addIngest', help: 'player.addIngestHelp', open: openIngestModal },
]

function pickAdd(open: () => unknown) {
    // The menu stays open while its button has the focus.
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur()

    open()
}

const saving = ref(false)

async function saveCurrent() {
    if (saving.value || !playlistStore.listId) return

    saving.value = true

    try {
        await playlistStore.save()
        indexStore.msgAlert('success', t('player.saveDone'), 2)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    } finally {
        saving.value = false
    }
}

async function discardChanges() {
    if (!window.confirm(t('player.discardQuestion'))) return

    const id = playlistStore.listId

    playlistStore.close()
    await playlistStore.open(id).catch(() => playlistStore.close())
}

// Saving is what puts the edits on air, so it gets the usual shortcut too.
function saveShortcut(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== 's') return
    if (!configStore.usesCalendar || tab.value !== 'playlists') return

    event.preventDefault()

    if (playlistStore.hasUnsavedChanges) saveCurrent()
}

onMounted(() => window.addEventListener('keydown', saveShortcut))
onBeforeUnmount(() => window.removeEventListener('keydown', saveShortcut))
</script>
<template>
    <div class="h-full">
        <PlayerControl />

        <!-- A folder plays what is in it; there is nothing to prepare or to schedule. -->
        <div
            v-if="configStore.playout.processing.mode !== 'playlist'"
            class="p-1 min-h-65 h-[calc(100vh-800px)] xl:h-[calc(100vh-480px)]"
        >
            <div class="h-full border border-b-2 border-base-content/30 rounded-sm shadow">
                <MediaBrowser :preview="previewBrowserFile" />
            </div>
        </div>

        <p v-else-if="!configStore.usesCalendar" class="alert m-2 text-sm">
            <i class="bi-info-circle" aria-hidden="true" />
            {{ t('schedule.fixedPlaylist') }}
        </p>

        <template v-else>
            <div class="flex flex-wrap items-center gap-2 px-2 pt-2">
                <div role="tablist" class="tabs tabs-box tabs-sm">
                    <button
                        role="tab"
                        class="tab gap-1.5"
                        :class="{ 'tab-active': tab === 'schedule' }"
                        :aria-selected="tab === 'schedule'"
                        @click="tab = 'schedule'"
                    >
                        <i class="bi-calendar-week" aria-hidden="true" />
                        {{ t('schedule.tab') }}
                    </button>
                    <button
                        role="tab"
                        class="tab gap-1.5"
                        :class="{ 'tab-active': tab === 'playlists' }"
                        :aria-selected="tab === 'playlists'"
                        @click="tab = 'playlists'"
                    >
                        <i class="bi-collection-play" aria-hidden="true" />
                        {{ t('library.tab') }}
                        <span
                            v-if="playlistStore.hasUnsavedChanges"
                            class="size-2 rounded-full bg-warning"
                            :title="t('player.unsavedHint')"
                        />
                    </button>
                </div>
                <span class="hidden text-xs text-base-content/60 lg:inline">
                    {{ t(tab === 'schedule' ? 'schedule.intro' : 'library.intro') }}
                </span>
            </div>

            <ScheduleCalendar
                v-if="tab === 'schedule'"
                @add="entryDraft = $event"
                @edit="entryDraft = $event"
                @open-playlist="openInEditor"
            />

            <template v-else>
                <div class="grid gap-1 p-1 lg:grid-cols-[14rem_minmax(0,1fr)] lg:h-[max(26rem,calc(100vh-520px))]">
                    <div class="max-h-56 overflow-hidden rounded-sm border border-base-content/30 shadow lg:max-h-none">
                        <PlaylistLibrary @select="selectPlaylist" @schedule="schedulePlaylist" />
                    </div>

                    <div
                        v-if="!editedPlaylist"
                        class="flex min-h-65 flex-col items-center justify-center gap-3 rounded-sm border border-base-content/30 p-6 text-center shadow"
                    >
                        <i class="bi-collection-play text-5xl text-base-content/30" aria-hidden="true" />
                        <p class="max-w-md text-sm text-base-content/70">{{ t('library.emptyEditor') }}</p>
                    </div>

                    <div v-else class="flex min-h-65 min-w-0 flex-col gap-1 h-[26rem] lg:h-auto">
                        <PlaylistHeader
                            :playlist="editedPlaylist"
                            :count="playlistStore.playlist.length"
                            :length="editedLength"
                            @select="selectPlaylist"
                            @schedule="schedulePlaylist"
                        />
                        <Splitpanes class="min-h-0 flex-1 border border-base-content/30 rounded-sm shadow">
                            <Pane
                                v-if="width > 739"
                                class="relative h-full bg-base-300! rounded-s"
                                min-size="0"
                                max-size="80"
                                size="22"
                            >
                                <MediaBrowser :preview="previewBrowserFile" />
                            </Pane>
                            <pane>
                                <PlaylistTable :edit-item="editPlaylistItem" :preview="setPreviewData" />
                            </pane>
                        </Splitpanes>
                    </div>
                </div>

                <div v-if="editedPlaylist" class="flex min-h-16 flex-wrap items-center gap-2 p-3">
                    <!-- One entry point for everything that can be added; it opens on hover, focus and click. -->
                    <div class="dropdown dropdown-top dropdown-hover">
                        <button type="button" tabindex="0" class="btn btn-sm btn-primary" aria-haspopup="menu">
                            <i class="bi-plus-lg" aria-hidden="true" />
                            {{ t('player.add') }}
                            <i class="bi-chevron-up text-xs" aria-hidden="true" />
                        </button>
                        <ul
                            tabindex="-1"
                            role="menu"
                            class="dropdown-content menu z-20 w-72 rounded-box border border-base-content/20 bg-base-100 p-2 shadow-xl"
                        >
                            <li v-for="option in addOptions" :key="option.label" role="none">
                                <button
                                    type="button"
                                    role="menuitem"
                                    class="items-start gap-3"
                                    @click="pickAdd(option.open)"
                                >
                                    <i class="mt-0.5 text-lg" :class="option.icon" aria-hidden="true" />
                                    <span class="flex min-w-0 flex-col text-left">
                                        <span class="font-bold">{{ t(option.label) }}</span>
                                        <span class="text-xs whitespace-normal text-base-content/70">
                                            {{ t(option.help) }}
                                        </span>
                                    </span>
                                </button>
                            </li>
                        </ul>
                    </div>
                    <div class="join">
                        <button
                            class="btn btn-sm join-item"
                            :title="t('player.import')"
                            :aria-label="t('player.import')"
                            @click="showImportModal = true"
                        >
                            <i class="bi-file-earmark-arrow-up" aria-hidden="true" />
                            <span class="hidden xl:inline">{{ t('player.importShort') }}</span>
                        </button>
                        <button
                            class="btn btn-sm join-item"
                            :title="t('player.generate')"
                            :aria-label="t('player.generate')"
                            @click="(mediaStore.getTree('', true), (showPlaylistGenerator = true))"
                        >
                            <i class="bi-magic" aria-hidden="true" />
                            <span class="hidden xl:inline">{{ t('player.generateShort') }}</span>
                        </button>
                    </div>
                    <div class="ms-auto flex flex-wrap items-center justify-end gap-2">
                        <span
                            v-if="playlistStore.hasUnsavedChanges"
                            class="flex items-center gap-1.5 text-sm font-semibold text-warning"
                            role="status"
                        >
                            <i class="bi-exclamation-circle-fill" aria-hidden="true" />
                            {{ t('player.unsavedHint') }}
                        </span>
                        <button
                            v-if="playlistStore.hasUnsavedChanges"
                            class="btn btn-sm btn-ghost"
                            :title="t('player.reset')"
                            @click="discardChanges"
                        >
                            <i class="bi-arrow-counterclockwise" aria-hidden="true" />
                            {{ t('player.discard') }}
                        </button>
                        <button
                            class="btn btn-sm"
                            :class="playlistStore.hasUnsavedChanges ? 'btn-warning save-attention' : 'btn-outline'"
                            :title="`${t('player.save')} (Ctrl+S)`"
                            :disabled="saving || !playlistStore.hasUnsavedChanges"
                            @click="saveCurrent"
                        >
                            <span v-if="saving" class="loading loading-spinner loading-xs" aria-hidden="true" />
                            <i
                                v-else
                                :class="playlistStore.hasUnsavedChanges ? 'bi-cloud-arrow-up-fill' : 'bi-check2-circle'"
                                aria-hidden="true"
                            />
                            {{ t(playlistStore.hasUnsavedChanges ? 'player.saveChanges' : 'player.saved') }}
                        </button>
                    </div>
                </div>
            </template>
        </template>

        <ScheduleEntryModal :entry="entryDraft" @close="entryDraft = null" />
        <PlaylistDialogs @select="selectPlaylist" />

        <GenericModal
            :show="showPreviewModal"
            :title="`${t('media.preview')}: ${previewName}`"
            :hide-buttons="true"
            :modal-action="closePlayer"
        >
            <div class="w-5xl max-w-full aspect-video">
                <VideoPlayer v-if="isVideo && previewSource" :src="previewSource.src" :type="previewSource.type" />
                <img v-else :src="previewUrl" class="img-fluid" :alt="previewName" />
            </div>
        </GenericModal>

        <GenericModal
            :show="showSourceModal"
            :title="t(editId === -1 ? 'player.addClip' : 'player.editClip')"
            :confirm-label="t(editId === -1 ? 'player.addClipConfirm' : 'player.saveClip')"
            :modal-action="processSource"
            :confirm-disabled="inspectingSource || !graphicsValid || (splitCount > 0 && hasGraphics)"
        >
            <div class="w-full md:w-[min(56rem,80vw)]">
                <div v-if="inspectingSource" role="status" class="flex justify-center py-2">
                    <span class="loading loading-spinner loading-sm" :aria-label="t('fileBrowser.loading')" />
                </div>
                <fieldset :disabled="inspectingSource" class="grid gap-5 md:grid-cols-2">
                    <div>
                        <p class="mb-1 flex items-center gap-2 text-sm text-base-content/70">
                            <i :class="KIND_ICONS[kind]" aria-hidden="true" />
                            {{ t(`player.kind_${kind}`) }}
                        </p>
                        <fieldset class="fieldset">
                            <legend class="fieldset-legend">{{ t('player.title') }}</legend>
                            <input
                                v-model="newSource.title"
                                type="text"
                                name="title"
                                class="input input-sm w-full"
                                :placeholder="t('player.titlePlaceholder')"
                            />
                        </fieldset>

                        <fieldset v-if="kind === 'web'" class="fieldset">
                            <legend class="fieldset-legend">{{ t('web.page') }}</legend>
                            <select v-model.number="clipWebPage" class="select select-sm w-full">
                                <option v-for="page in webPages" :key="page.id" :value="page.id">
                                    {{ page.name }}
                                </option>
                                <option v-if="!webPages.some((page) => page.id === clipWebPage)" :value="clipWebPage">
                                    {{ t('player.missingPage', { source: newSource.source }) }}
                                </option>
                            </select>
                        </fieldset>
                        <fieldset v-else-if="kind === 'ingest'" class="fieldset">
                            <legend class="fieldset-legend">{{ t('ingest.one') }}</legend>
                            <select v-model.number="clipIngest" class="select select-sm w-full">
                                <option v-for="input in ingestStore.inputs" :key="input.id" :value="input.id">
                                    {{ ingestLabel(input) }}
                                </option>
                                <option
                                    v-if="!ingestStore.inputs.some((input) => input.id === clipIngest)"
                                    :value="clipIngest"
                                >
                                    {{ t('ingest.missing') }}
                                </option>
                            </select>
                        </fieldset>
                        <fieldset v-else class="fieldset">
                            <legend class="fieldset-legend">
                                {{ t(kind === 'live' ? 'player.liveUrl' : 'player.fileOrUrl') }}
                            </legend>
                            <div class="join w-full">
                                <input
                                    v-model="newSource.source"
                                    type="text"
                                    name="source"
                                    class="input input-sm join-item w-full min-w-0"
                                    @change="remeasure"
                                />
                                <button
                                    type="button"
                                    class="btn btn-sm join-item"
                                    :title="t('fileBrowser.title')"
                                    :aria-label="t('fileBrowser.title')"
                                    @click="sourceBrowserField = 'source'"
                                >
                                    <i class="bi-folder2-open" aria-hidden="true" />
                                </button>
                            </div>
                        </fieldset>

                        <template v-if="fields.inPoint">
                            <div class="grid grid-cols-2 gap-3">
                                <fieldset class="fieldset">
                                    <legend class="fieldset-legend">{{ t('player.in') }}</legend>
                                    <TimePicker v-model="newSource.in" />
                                </fieldset>
                                <fieldset class="fieldset">
                                    <legend class="fieldset-legend">{{ t('player.out') }}</legend>
                                    <TimePicker v-model="newSource.out" />
                                </fieldset>
                            </div>
                            <p class="text-xs text-base-content/70">
                                {{
                                    t('player.fileTimes', {
                                        duration: secToHMS(newSource.duration),
                                        airtime: secToHMS(Math.max(0, newSource.out - newSource.in)),
                                    })
                                }}
                            </p>
                        </template>
                        <fieldset v-else class="fieldset">
                            <legend class="fieldset-legend">{{ t('player.airtime') }}</legend>
                            <TimePicker v-model="airtime" />
                            <span class="label text-wrap">{{ t(`player.airtimeHelp_${kind}`) }}</span>
                        </fieldset>

                        <fieldset v-if="fields.audio" class="fieldset">
                            <legend class="fieldset-legend">{{ t('player.audio') }}</legend>
                            <div class="join w-full">
                                <input
                                    v-model="newSource.audio"
                                    type="text"
                                    name="audio"
                                    class="input input-sm join-item w-full min-w-0"
                                    :placeholder="t('player.audioSourcePlaceholder')"
                                />
                                <button
                                    type="button"
                                    class="btn btn-sm join-item"
                                    :title="t('fileBrowser.title')"
                                    :aria-label="t('fileBrowser.title')"
                                    @click="sourceBrowserField = 'audio'"
                                >
                                    <i class="bi-folder2-open" aria-hidden="true" />
                                </button>
                            </div>
                        </fieldset>
                        <fieldset class="fieldset mt-2 rounded-box w-full">
                            <label class="fieldset-label text-base-content">
                                <input v-model="newSource.ad" type="checkbox" class="checkbox" />
                                {{ t('player.ad') }}
                            </label>
                            <span class="label text-wrap">{{ t('player.adHelp') }}</span>
                        </fieldset>

                        <template v-if="fields.split">
                            <hr class="h-px my-2 bg-base-content/20 border-0" />

                            <h4 class="font-bold">{{ t('player.splitVideo') }}</h4>

                            <fieldset class="fieldset">
                                <legend class="fieldset-legend">{{ t('player.cuts') }}</legend>
                                <input
                                    v-model="splitCount"
                                    :disabled="hasGraphics"
                                    type="number"
                                    min="0"
                                    step="1"
                                    class="input input-sm w-full"
                                    @change="splitClip"
                                />
                                <span class="label text-wrap">{{ t('player.cutsHelp') }}</span>
                            </fieldset>

                            <p v-if="hasGraphics" class="text-sm text-base-content/70">
                                {{ t('graphicsEditor.splitHelp') }}
                            </p>
                            <div v-for="time in splitTimes" :key="time.id" class="form-control mt-2">
                                <TimePicker v-model="time.val" />
                            </div>
                        </template>

                        <button
                            v-if="editId >= 0"
                            type="button"
                            class="btn btn-sm btn-ghost mt-4 text-error"
                            @click="deleteEditedClip"
                        >
                            <i class="bi-trash" aria-hidden="true" />
                            {{ t('player.deleteClip') }}
                        </button>
                    </div>
                    <fieldset v-if="fields.graphics" :disabled="splitCount > 0" class="min-w-0">
                        <p v-if="splitCount > 0" class="text-sm text-base-content/70">
                            {{ t('graphicsEditor.splitHelp') }}
                        </p>
                        <PlaylistGraphicsEditor
                            v-if="showSourceModal"
                            v-model="newSource.graphics"
                            :duration="Math.max(0, newSource.out - newSource.in)"
                            :load="loadSourcePaths"
                            :channel="configStore.channels[configStore.i]?.id"
                            @validity="graphicsValid = $event"
                        />
                    </fieldset>
                    <p v-else class="self-start rounded-md bg-base-200 p-3 text-sm text-base-content/70">
                        <i class="bi-info-circle" aria-hidden="true" />
                        {{ t('player.noGraphicsIngest') }}
                    </p>
                </fieldset>
            </div>
        </GenericModal>

        <FileBrowserModal
            :show="Boolean(sourceBrowserField)"
            :initial-path="sourceBrowserPath"
            path-format="absolute"
            :extensions="configStore.playout.storage.extensions"
            :load="loadSourcePaths"
            @select="selectSourcePath"
            @close="sourceBrowserField = undefined"
        />

        <GenericModal
            :show="showWebModal"
            :title="t('web.addToPlaylist')"
            :modal-action="addWebPage"
            :confirm-disabled="!webPageId || webDuration <= 0"
        >
            <div class="w-full md:w-96">
                <p v-if="webPages.length === 0" class="text-sm text-base-content/70">{{ t('web.noPages') }}</p>
                <template v-else>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('web.page') }}</legend>
                        <select v-model.number="webPageId" class="select select-sm w-full">
                            <option v-for="page in webPages" :key="page.id" :value="page.id">{{ page.name }}</option>
                        </select>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('player.duration') }}</legend>
                        <TimePicker v-model="webDuration" />
                    </fieldset>
                </template>
            </div>
        </GenericModal>

        <GenericModal
            :show="showIngestModal"
            :title="t('ingest.addToPlaylist')"
            :modal-action="addIngestInput"
            :confirm-disabled="!ingestInputId || ingestSlotDuration <= 0"
        >
            <div class="w-full md:w-96">
                <p v-if="ingestInputs.length === 0" class="text-sm text-base-content/70">{{ t('ingest.none') }}</p>
                <template v-else>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('ingest.one') }}</legend>
                        <select
                            v-model.number="ingestInputId"
                            class="select select-sm w-full"
                            @change="selectIngestInput"
                        >
                            <option v-for="input in ingestInputs" :key="input.id" :value="input.id">
                                {{ ingestLabel(input) }}
                            </option>
                        </select>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('player.duration') }}</legend>
                        <TimePicker v-model="ingestSlotDuration" />
                        <span class="label text-wrap">{{ t('ingest.slotHelp') }}</span>
                    </fieldset>
                </template>
            </div>
        </GenericModal>

        <GenericModal
            :show="showImportModal"
            :title="t('player.import')"
            :confirm-label="t('player.importConfirm')"
            :modal-action="importPlaylist"
        >
            <div class="flex w-full flex-col gap-2 md:w-96">
                <input
                    type="file"
                    class="file-input file-input-sm w-full"
                    accept=".m3u,.m3u8,.txt,text/plain,audio/x-mpegurl"
                    @change="onFileChange"
                />
                <p class="text-xs text-base-content/70">{{ t('player.importHelp') }}</p>
            </div>
        </GenericModal>

        <PlaylistGenerator v-if="showPlaylistGenerator" :close="closeGenerator" />
    </div>
</template>
