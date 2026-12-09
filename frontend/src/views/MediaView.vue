<script setup lang="ts">
// @ts-ignore
import { Splitpanes, Pane } from 'splitpanes'

import { computed, ref, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { storeToRefs } from 'pinia'
import { useWindowSize } from '@vueuse/core'
import { useHead } from '@unhead/vue'

import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'
import { useMedia } from '@/stores/media'
import { useIngest } from '@/stores/ingest'
import { useWebPages } from '@/stores/webPages'
import { useVideoProjects } from '@/stores/videoProjects'

import GenericModal from '@/components/utils/GenericModal.vue'
import VideoPlayer from '@/components/utils/VideoPlayer.vue'
import FileBrowserModal from '@/components/utils/FileBrowserModal.vue'
import IngestPane from '@/components/media/IngestPane.vue'
import WebPagesPane from '@/components/media/WebPagesPane.vue'
import VideoPane from '@/components/media/VideoPane.vue'

import { authFetch } from '@/composables/authFetch'
import { channelTime } from '@/composables/channelTime'
import { stringFormatter } from '@/composables/helper'
import { createFilePreviewUrl, downloadFile } from '@/composables/fileAccess'
import { browseChannelPaths } from '@/composables/fileBrowser'
import { useFileUpload } from '@/composables/useFileUpload'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const { width } = useWindowSize({ initialWidth: 800 })
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const webPages = useWebPages()
const videos = useVideoProjects()
const ingest = useIngest()
const { toMin, secToHMS, fileSize, mediaType, filename, parent, dir_file } = stringFormatter()
const { format } = channelTime(
    () => configStore.channelTimezone,
    () => locale.value,
)
const { i } = storeToRefs(useConfig())
const {
    uploadTask,
    currentNumber,
    currentProgress,
    overallProgress,
    uploading,
    resetUploadState,
    uploadFiles: uploadFilesComposable,
} = useFileUpload()

/** Whether the item to delete is a folder, as listed by the server. */
const deleteIsFolder = ref(false)
/** Items inside the folder to delete; `undefined` while it is counted. */
const deleteCount = ref<number>()

async function askDelete(path: string, isFolder: boolean) {
    deleteName.value = path
    deleteIsFolder.value = isFolder
    deleteCount.value = isFolder ? undefined : 0
    recursive.value = false
    showDeleteModal.value = true

    if (!isFolder) return

    try {
        const listing = await authFetch<{ folders?: unknown[]; files?: unknown[] }>(
            `/api/file/${configStore.channels[configStore.i]?.id}/browse`,
            {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify({ source: path, folders_only: false }),
            },
        )

        if (deleteName.value === path) deleteCount.value = (listing.folders?.length ?? 0) + (listing.files?.length ?? 0)
    } catch {
        if (deleteName.value === path) deleteCount.value = 0
    }
}

/** A file or folder to move into another folder of the storage. */
const moving = ref<{ path: string; name: string }>()

function loadFolders(path: string, initial: boolean, signal: AbortSignal) {
    const channel = configStore.channels[configStore.i]?.id
    if (!channel) throw new Error(t('error.notFound'))
    return browseChannelPaths(channel, path, initial, signal)
}

async function moveTo(folder: string) {
    const item = moving.value
    moving.value = undefined

    if (!item) return

    const target = `/${folder}/${item.name}`.replace(/\/[/]+/g, '/')

    if (target === item.path) return

    try {
        await authFetch<void>(`/api/file/${configStore.channels[configStore.i]?.id}/rename`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ source: item.path, target }),
        })
        indexStore.msgAlert('success', t('media.moved', { name: item.name }), 2)
        mediaStore.getTree(mediaStore.folderTree.source)
    } catch (e) {
        indexStore.msgAlert('error', `${t('media.moveError')}: ${e}`, 4)
    }
}

const horizontal = ref(false)
const deleteName = ref('')
const recursive = ref(false)
const renameOldName = ref('')
const renameOldPath = ref('')
const renameNewName = ref('')
const renameIsFolder = ref(false)
const previewName = ref('')
const previewUrl = ref('')
const previewSource = ref<{ src: string; type: string }>()
const isVideo = ref(false)
const showDeleteModal = ref(false)
const showPreviewModal = ref(false)
const showRenameModal = ref(false)
const showCreateModal = ref(false)
const showUploadModal = ref(false)
const extensions = ref('')
const extensionsArr = ref([] as string[])
const folderName = ref({} as Folder)
const inputFiles = ref([] as File[])
const fileInputName = ref()
const lastPath = ref('')

type Section = 'files' | 'video' | 'web' | 'ingest'

// Files, generated videos, web pages and live inputs are all media; each has a tab. The address
// keeps the tab, so links and the back button restore it.
const section = computed<Section>({
    get: () => {
        const value = route.query.section

        return value === 'video' || value === 'web' || value === 'ingest' ? value : 'files'
    },
    set: (value) => {
        if (value === section.value) return

        const query = { ...route.query, section: value === 'files' ? undefined : value }

        router.push({ query })
    },
})
const webPane = ref<InstanceType<typeof WebPagesPane>>()
const videoPane = ref<InstanceType<typeof VideoPane>>()
const ingestPane = ref<InstanceType<typeof IngestPane>>()
const channelId = computed(() => configStore.channels[configStore.i]?.id ?? 0)
const canManage = computed(() => authStore.role !== 'user')
const tabs = computed<{ id: Section; label: string; icon: string; count: number }[]>(() => [
    {
        id: 'files',
        label: t('media.files'),
        icon: 'bi-collection-play',
        count: mediaStore.folderTree.files?.length ?? 0,
    },
    { id: 'video', label: t('video.title'), icon: 'bi-camera-reels', count: videos.projects.length },
    { id: 'web', label: t('web.title'), icon: 'bi-globe2', count: webPages.pages.length },
    { id: 'ingest', label: t('ingest.title'), icon: 'bi-broadcast', count: ingest.inputs.length },
])
const sectionLoading = computed(() => {
    switch (section.value) {
        case 'files':
            return mediaStore.isLoading
        case 'video':
            // The editor shows its own progress and must stay usable.
            return videos.isLoading && !videoPane.value?.editorOpen
        case 'web':
            return webPages.isLoading
        default:
            return ingest.isLoading
    }
})

// Name, duration and actions always fit; size and date join on wider screens.
const fileGrid =
    'grid grid-cols-[minmax(0,1fr)_96px_176px] md:grid-cols-[minmax(0,1fr)_96px_92px_176px] lg:grid-cols-[minmax(0,1fr)_96px_92px_150px_176px]'
const folderIsEmpty = computed(
    () => (mediaStore.folderTree.folders?.length ?? 0) === 0 && (mediaStore.folderTree.files?.length ?? 0) === 0,
)
const fileSummary = computed(() => {
    const files = mediaStore.folderTree.files ?? []

    return {
        count: files.length,
        duration: files.reduce((total, file) => total + (file.duration || 0), 0),
        size: files.reduce((total, file) => total + (file.size ?? 0), 0),
    }
})

function itemPath(name: string) {
    return `/${mediaStore.folderTree.source}/${name}`.replace(/\/[/]+/g, '/')
}

function fileIcon(name: string) {
    switch (mediaType(name)) {
        case 'audio':
            return 'bi-music-note-beamed'
        case 'video':
            return 'bi-film'
        case 'image':
            return 'bi-file-earmark-image'
        default:
            return 'bi-file-binary'
    }
}

async function loadVideos() {
    try {
        await videos.load(channelId.value)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

async function loadWebPages() {
    try {
        await webPages.load(channelId.value)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

function openFolder(path: string) {
    mediaStore.getTree(path)
}

document.title = `${t('button.media')} | ffplayout`

onMounted(async () => {
    const config_extensions = configStore.playout.storage.extensions
    let extra_extensions = configStore.channels[configStore.i]?.extra_extensions || []

    if (typeof extra_extensions === 'string') {
        extra_extensions = extra_extensions.split(',')
    }

    extensionsArr.value = [...config_extensions, ...extra_extensions].map((ext) => {
        return `.${ext}`
    })

    extensions.value = extensionsArr.value.join(', ')

    loadWebPages()
    loadVideos()

    if (!mediaStore.folderTree.parent || !mediaStore.currentPath) {
        await mediaStore.getTree('')
    }
})

useHead({
    title: computed(() => t('button.media')),
})

watch([width], () => {
    if (width.value < 640) {
        horizontal.value = true
    } else {
        horizontal.value = false
    }
})

// A folder can hold tens of thousands of clips. Render the rows in steps
// while scrolling instead of all at once.
const FILE_ROWS_STEP = 300
const fileRowLimit = ref(FILE_ROWS_STEP)
const visibleFiles = computed(() => (mediaStore.folderTree.files ?? []).slice(0, fileRowLimit.value))

watch(
    () => mediaStore.folderTree.source,
    () => {
        fileRowLimit.value = FILE_ROWS_STEP
    },
)

function showMoreFiles(event: Event) {
    const list = event.target as HTMLElement
    const total = mediaStore.folderTree.files?.length ?? 0

    if (fileRowLimit.value < total && list.scrollTop + list.clientHeight >= list.scrollHeight - 600) {
        fileRowLimit.value += FILE_ROWS_STEP
    }
}

watch([i], () => {
    mediaStore.getTree('')
    loadWebPages()
    loadVideos()
})

// A finished video is a new file; show it when the file list is opened.
watch(section, (current, previous) => {
    if (previous === 'video' && current === 'files') mediaStore.getTree(mediaStore.folderTree.source)
})

function handleDragStart(event: any, itemData: any) {
    event.dataTransfer.setData('application/json', JSON.stringify(itemData))
}

function handleDragOver(event: any) {
    event.target.style.fontWeight = 'bold'

    if (event.target.firstChild?.classList?.contains('bi-folder-fill')) {
        event.target.firstChild.classList.remove('bi-folder-fill')
        event.target.firstChild.classList.add('bi-folder2-open')
    }
}

function handleDragLeave(event: any) {
    if (event.target && event.target.style) {
        event.target.style.fontWeight = null
    }

    if (event.target.firstChild?.classList?.contains('bi-folder2-open')) {
        event.target.firstChild.classList.remove('bi-folder2-open')
        event.target.firstChild.classList.add('bi-folder-fill')
    }
}

async function handleDrop(event: any, targetFolder: any, isParent: boolean | null) {
    const itemData = JSON.parse(event.dataTransfer.getData('application/json'))
    const source = `/${mediaStore.folderTree.source}/${itemData.name}`.replace(/\/[/]+/g, '/')
    let target

    if (isParent === null) {
        target = `${targetFolder}/${itemData.name}`.replace(/\/[/]+/g, '/')
    } else if (isParent) {
        target = `/${parent(mediaStore.folderTree.source)}/${targetFolder.name}/${itemData.name}`.replace(
            /\/[/]+/g,
            '/',
        )
    } else {
        target = `/${mediaStore.folderTree.source}/${targetFolder.name}/${itemData.name}`.replace(/\/[/]+/g, '/')
    }

    event.target.style.fontWeight = null

    if (event.target.firstChild?.classList?.contains('bi-folder2-open')) {
        event.target.firstChild.classList.remove('bi-folder2-open')
        event.target.firstChild.classList.add('bi-folder-fill')
    }

    if (source !== target) {
        await authFetch<void>(`/api/file/${configStore.channels[configStore.i]?.id}/rename`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ source, target }),
        })
            .then(() => {
                mediaStore.getTree(mediaStore.folderTree.source)
            })
            .catch((e) => {
                indexStore.msgAlert('error', `${t('media.moveError')}: ${e}`, 3)
            })
    }
}

/** Saves a file of the open folder to the computer of the user. */
async function download(name: string) {
    const path = `/${mediaStore.folderTree.parent}/${mediaStore.folderTree.source}/${name}`.replace(/\/[/]+/g, '/')

    try {
        await downloadFile(configStore.channels[configStore.i]?.id, path)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 5)
    }
}

async function setPreviewData(path: string) {
    /*
        Set path and player options for video preview.
    */
    let fullPath = path
    if (!path.includes('/')) {
        fullPath = `/${mediaStore.folderTree.parent}/${mediaStore.folderTree.source}/${path}`.replace(/\/[/]+/g, '/')
    }

    previewName.value = fullPath.split('/').slice(-1)[0] || ''

    try {
        previewUrl.value = await createFilePreviewUrl(configStore.channels[configStore.i]?.id, fullPath)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 5)
        return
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

async function deleteFileOrFolder(del: boolean) {
    /*
        Delete function, works for files and folders.
    */
    showDeleteModal.value = false

    if (del) {
        await authFetch<void>(`/api/file/${configStore.channels[configStore.i]?.id}/remove`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ source: deleteName.value, recursive: recursive.value }),
        })
            .then(() => {
                mediaStore.getTree(mediaStore.folderTree.source)
            })
            .catch((e) => {
                indexStore.msgAlert('error', `${t('media.deleteError')}: ${e}`, 5)
            })

        recursive.value = false
    }

    deleteName.value = ''
}

function setRenameValues(path: string, isFolder: boolean) {
    const filepath = dir_file(path)

    renameOldName.value = filepath.file
    renameOldPath.value = filepath.dir
    renameNewName.value = filepath.file
    renameIsFolder.value = isFolder
    showRenameModal.value = true
}

async function renameFile(ren: boolean) {
    /*
        Form submit for file rename request.
    */
    showRenameModal.value = false

    if (ren && renameOldName.value !== renameNewName.value) {
        await authFetch<void>(`/api/file/${configStore.channels[configStore.i]?.id}/rename`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({
                source: `${renameOldPath.value}${renameOldName.value}`,
                target: `${renameOldPath.value}${renameNewName.value}`,
            }),
        })
            .then(() => {
                mediaStore.getTree(mediaStore.folderTree.source)
            })
            .catch((e) => {
                indexStore.msgAlert('error', `${t('media.moveError')}: ${e}`, 3)
            })
    }

    renameOldName.value = ''
    renameOldPath.value = ''
    renameNewName.value = ''
    renameIsFolder.value = false
}

function closePlayer() {
    showPreviewModal.value = false
    isVideo.value = false
}

async function createFolder(create: boolean) {
    showCreateModal.value = false

    if (create) {
        const path = `${mediaStore.folderTree.source}/${folderName.value.name}`.replace(/\/[/]+/g, '/')
        lastPath.value = mediaStore.folderTree.source

        if (mediaStore.folderTree.folders.some((folder) => folder.name === folderName.value.name?.trim())) {
            indexStore.msgAlert('warning', `${t('media.folderExists')}! "${folderName.value.name}"`, 2)

            return
        }

        await authFetch(`/api/file/${configStore.channels[configStore.i]?.id}/create-folder`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ source: path }),
        })
            .then(() => {
                indexStore.msgAlert('success', t('media.folderCreate'), 2)
            })
            .catch((e: string) => {
                indexStore.msgAlert('error', `${t('media.folderError')}: ${e}`, 3)
                indexStore.alertVariant = 'error'
            })

        mediaStore.getTree(lastPath.value)
    }

    folderName.value = {} as Folder
}

function onFileChange(evt: any) {
    const files = evt.target.files || evt.dataTransfer.files

    if (!files.length) {
        return
    }

    inputFiles.value = files
}

async function uploadFiles(upl: boolean) {
    if (upl) {
        await authStore.inspectToken()
        lastPath.value = mediaStore.folderTree.source

        const filesToUpload = Array.from(inputFiles.value).filter((file) => {
            if (mediaStore.folderTree.files.find((f) => f.name === file.name)) {
                indexStore.msgAlert('warning', t('media.fileExists'), 3)
                return false
            }
            return true
        })

        try {
            await uploadFilesComposable(filesToUpload, {
                buildRequest: (_file, currentIndex, batchCount) => ({
                    url: `/api/file/${configStore.channels[configStore.i]?.id}/upload?path=${encodeURIComponent(
                        mediaStore.crumbs[mediaStore.crumbs.length - 1]?.path ?? '',
                    )}`,
                    headers: authStore.authHeader,
                    method: 'PUT',
                    currentIndex,
                    batchCount,
                }),
            })
        } catch (err: any) {
            indexStore.msgAlert('error', err.message || t('media.folderError'), 3)
        }

        uploadTask.value = t('media.uploadDone')
        mediaStore.getTree(lastPath.value)

        setTimeout(() => {
            fileInputName.value = null
            inputFiles.value = []
            resetUploadState()
            showUploadModal.value = false
        }, 1500)
    } else {
        fileInputName.value = null
        inputFiles.value = []
        resetUploadState()
        showUploadModal.value = false
    }
}
</script>
<template>
    <div>
        <div class="flex h-[calc(100vh-140px)] min-h-96 flex-col px-2">
            <div class="flex flex-wrap items-center justify-between gap-2 px-1 pb-2">
                <div role="tablist" class="tabs tabs-border" :aria-label="t('button.media')">
                    <button
                        v-for="tab in tabs"
                        :key="tab.id"
                        role="tab"
                        class="tab gap-2"
                        :class="{ 'tab-active font-bold': section === tab.id }"
                        :aria-selected="section === tab.id"
                        @click="section = tab.id"
                    >
                        <i :class="tab.icon" aria-hidden="true" />
                        {{ tab.label }}
                        <span class="badge badge-sm" :class="section === tab.id ? 'badge-primary' : 'badge-ghost'">
                            {{ tab.count }}
                        </span>
                    </button>
                </div>

                <div class="flex items-center gap-2">
                    <template v-if="section === 'files'">
                        <button class="btn btn-sm" @click="showCreateModal = true">
                            <i class="bi-folder-plus" aria-hidden="true" />
                            <span class="hidden sm:inline">{{ t('media.create') }}</span>
                        </button>
                        <button class="btn btn-sm btn-primary" @click="showUploadModal = true">
                            <i class="bi-upload" aria-hidden="true" />
                            <span class="hidden sm:inline">{{ t('media.upload') }}</span>
                        </button>
                    </template>
                    <button
                        v-else-if="section === 'video' && !videoPane?.editorOpen"
                        class="btn btn-sm btn-primary"
                        @click="videoPane?.create()"
                    >
                        <i class="bi-magic" aria-hidden="true" />
                        {{ t('video.new') }}
                    </button>
                    <button
                        v-else-if="section === 'web' && canManage"
                        class="btn btn-sm btn-primary"
                        @click="webPane?.create()"
                    >
                        <i class="bi-plus-lg" aria-hidden="true" />
                        {{ t('web.newPage') }}
                    </button>
                    <button
                        v-else-if="section === 'ingest' && canManage"
                        class="btn btn-sm btn-primary"
                        @click="ingestPane?.create()"
                    >
                        <i class="bi-plus-lg" aria-hidden="true" />
                        {{ t('ingest.new') }}
                    </button>
                </div>
            </div>

            <div
                class="relative min-h-0 grow overflow-hidden rounded-box border border-base-content/20 bg-base-100 shadow"
            >
                <div v-if="sectionLoading" class="absolute inset-0 z-10 flex justify-center bg-base-100/70">
                    <span class="loading loading-spinner loading-lg" />
                </div>

                <div v-if="section === 'files'" class="flex h-full flex-col">
                    <nav class="breadcrumbs shrink-0 border-b border-base-content/20 px-3 text-sm">
                        <ul @dragover.prevent>
                            <li
                                v-for="(crumb, index) in mediaStore.crumbs"
                                :key="index"
                                @drop="handleDrop($event, crumb.path, null)"
                                @dragover="handleDragOver"
                                @dragleave="handleDragLeave"
                            >
                                <button
                                    v-if="mediaStore.crumbs.length > 1 && mediaStore.crumbs.length - 1 > index"
                                    @click="openFolder(crumb.path)"
                                >
                                    <i class="bi-folder-fill me-1" />
                                    {{ crumb.text }}
                                </button>
                                <span v-else><i class="bi-folder-fill me-1" /> {{ crumb.text }}</span>
                            </li>
                        </ul>
                    </nav>

                    <Splitpanes :horizontal="horizontal" class="min-h-0 grow">
                        <Pane min-size="14" max-size="80" size="20" class="h-full bg-base-200">
                            <ul
                                v-if="mediaStore.folderTree.parent"
                                class="h-full list-none overflow-y-auto text-sm"
                                @dragover.prevent
                            >
                                <template v-if="mediaStore.folderTree.parent_folders.length > 0">
                                    <li
                                        v-for="folder in mediaStore.folderTree.parent_folders"
                                        :key="folder.uid"
                                        class="border-b border-base-content/10"
                                        :class="
                                            filename(mediaStore.folderTree.source) === folder.name
                                                ? 'bg-primary/15 font-bold'
                                                : 'hover:bg-base-300'
                                        "
                                        @drop="handleDrop($event, folder, true)"
                                        @dragover="handleDragOver"
                                        @dragleave="handleDragLeave"
                                    >
                                        <button
                                            class="block w-full cursor-pointer truncate px-3 py-1.5 text-left"
                                            :title="folder.name"
                                            @click="
                                                openFolder(`/${parent(mediaStore.folderTree.source)}/${folder.name}`)
                                            "
                                        >
                                            <i class="bi-folder-fill" />
                                            {{ folder.name }}
                                        </button>
                                    </li>
                                </template>
                                <li v-else class="border-b border-base-content/10 bg-primary/15 font-bold">
                                    <button
                                        class="block w-full cursor-pointer truncate px-3 py-1.5 text-left"
                                        @click="openFolder('')"
                                    >
                                        <i class="bi-folder-fill" />
                                        {{ mediaStore.folderTree.parent }}
                                    </button>
                                </li>
                            </ul>
                        </Pane>
                        <Pane class="h-full bg-base-100!">
                            <div class="flex h-full flex-col text-sm">
                                <div
                                    class="shrink-0 border-b border-base-content/20 py-2 font-bold text-base-content/70"
                                    :class="fileGrid"
                                >
                                    <div class="px-3">{{ t('media.name') }}</div>
                                    <div class="px-2 text-right">{{ t('player.duration') }}</div>
                                    <div class="hidden px-2 text-right md:block">{{ t('media.size') }}</div>
                                    <div class="hidden px-2 lg:block">{{ t('media.modified') }}</div>
                                    <div class="px-3 text-right">{{ t('media.actions') }}</div>
                                </div>

                                <ul
                                    v-if="mediaStore.folderTree.parent"
                                    class="min-h-0 grow list-none overflow-y-auto"
                                    @dragover.prevent
                                    @scroll.passive="showMoreFiles"
                                >
                                    <li
                                        v-for="folder in mediaStore.folderTree.folders"
                                        :key="folder.uid"
                                        class="items-center border-b border-base-content/10 hover:bg-base-200"
                                        :class="fileGrid"
                                        @drop="handleDrop($event, folder, false)"
                                        @dragover="handleDragOver"
                                        @dragleave="handleDragLeave"
                                    >
                                        <button
                                            class="cursor-pointer truncate px-3 py-1.5 text-left"
                                            :title="folder.name"
                                            @click="openFolder(`/${mediaStore.folderTree.source}/${folder.name}`)"
                                        >
                                            <i class="bi-folder-fill" />
                                            {{ folder.name }}
                                        </button>
                                        <div class="px-2 text-right text-base-content/40">—</div>
                                        <div class="hidden px-2 text-right text-base-content/40 md:block">—</div>
                                        <div class="hidden px-2 text-base-content/40 lg:block">—</div>
                                        <div class="flex justify-end gap-1 px-2">
                                            <button
                                                class="btn btn-ghost btn-xs"
                                                :title="t('media.rename')"
                                                :aria-label="`${t('media.rename')}: ${folder.name}`"
                                                @click="setRenameValues(itemPath(folder.name), true)"
                                            >
                                                <i class="bi-pencil-square" aria-hidden="true" />
                                            </button>
                                            <button
                                                class="btn btn-ghost btn-xs opacity-50 hover:opacity-100 focus-visible:opacity-100"
                                                :title="t('media.delete')"
                                                :aria-label="`${t('media.delete')}: ${folder.name}`"
                                                @click="askDelete(itemPath(folder.name), true)"
                                            >
                                                <i class="bi-x-circle-fill" aria-hidden="true" />
                                            </button>
                                        </div>
                                    </li>
                                    <li
                                        v-for="(element, index) in visibleFiles"
                                        :id="`file_${index}`"
                                        :key="element.name"
                                        class="items-center border-b border-base-content/10 hover:bg-base-200"
                                        :class="fileGrid"
                                        draggable="true"
                                        @dragstart="handleDragStart($event, element)"
                                    >
                                        <div class="cursor-grab truncate px-3 py-1.5" :title="element.name">
                                            <i :class="fileIcon(element.name)" aria-hidden="true" />
                                            {{ element.name }}
                                        </div>
                                        <div class="px-2 text-right whitespace-nowrap tabular-nums">
                                            {{ toMin(element.duration) }}
                                        </div>
                                        <div class="hidden px-2 text-right tabular-nums md:block">
                                            {{ element.size ? fileSize(element.size, 1) : '—' }}
                                        </div>
                                        <div class="hidden truncate px-2 lg:block">
                                            {{ element.modified ? format(element.modified * 1000) : '—' }}
                                        </div>
                                        <div class="flex justify-end gap-1 px-2">
                                            <button
                                                class="btn btn-ghost btn-xs"
                                                :title="t('media.preview')"
                                                :aria-label="`${t('media.preview')}: ${element.name}`"
                                                @click=";((showPreviewModal = true), setPreviewData(element.name))"
                                            >
                                                <i class="bi-play-fill" aria-hidden="true" />
                                            </button>
                                            <button
                                                class="btn btn-ghost btn-xs"
                                                :title="t('media.download')"
                                                :aria-label="`${t('media.download')}: ${element.name}`"
                                                @click="download(element.name)"
                                            >
                                                <i class="bi-download" aria-hidden="true" />
                                            </button>
                                            <button
                                                class="btn btn-ghost btn-xs"
                                                :title="t('media.rename')"
                                                :aria-label="`${t('media.rename')}: ${element.name}`"
                                                @click="setRenameValues(itemPath(element.name), false)"
                                            >
                                                <i class="bi-pencil-square" aria-hidden="true" />
                                            </button>
                                            <button
                                                class="btn btn-ghost btn-xs"
                                                :title="t('media.moveTo')"
                                                :aria-label="`${t('media.moveTo')}: ${element.name}`"
                                                @click="moving = { path: itemPath(element.name), name: element.name }"
                                            >
                                                <i class="bi-folder-symlink" aria-hidden="true" />
                                            </button>
                                            <button
                                                class="btn btn-ghost btn-xs opacity-50 hover:opacity-100 focus-visible:opacity-100"
                                                :title="t('media.delete')"
                                                :aria-label="`${t('media.delete')}: ${element.name}`"
                                                @click="askDelete(itemPath(element.name), false)"
                                            >
                                                <i class="bi-x-circle-fill" aria-hidden="true" />
                                            </button>
                                        </div>
                                    </li>
                                    <li
                                        v-if="folderIsEmpty && !mediaStore.isLoading"
                                        class="flex flex-col items-center gap-3 p-10 text-center text-base-content/60"
                                    >
                                        <i class="bi-folder2-open text-5xl text-base-content/40" aria-hidden="true" />
                                        {{ t('media.emptyFolder') }}
                                    </li>
                                </ul>

                                <div
                                    class="flex shrink-0 flex-wrap gap-x-4 border-t border-base-content/20 px-3 py-1.5 text-xs text-base-content/70"
                                >
                                    <span>{{
                                        t('media.folderCount', { count: mediaStore.folderTree.folders.length })
                                    }}</span>
                                    <span>{{ t('media.fileCount', { count: fileSummary.count }) }}</span>
                                    <span v-if="fileSummary.count">{{ secToHMS(fileSummary.duration) }}</span>
                                    <span v-if="fileSummary.size">{{ fileSize(fileSummary.size, 1) }}</span>
                                </div>
                            </div>
                        </Pane>
                    </Splitpanes>
                </div>

                <div v-else-if="section === 'video'" class="h-full overflow-y-auto">
                    <VideoPane ref="videoPane" :channel="channelId" />
                </div>

                <div v-else-if="section === 'web'" class="h-full overflow-y-auto">
                    <WebPagesPane ref="webPane" :channel="channelId" :can-manage="canManage" />
                </div>

                <div v-else class="h-full overflow-y-auto">
                    <IngestPane ref="ingestPane" :can-manage="canManage" />
                </div>
            </div>
        </div>

        <GenericModal
            :show="showDeleteModal"
            :title="`${t('media.delete')} ${deleteIsFolder ? t('media.folder') : t('media.file')}`"
            :text="`${t('media.deleteQuestion')}:\n${deleteName}`"
            :confirm-label="t('media.delete')"
            :confirm-disabled="deleteIsFolder && (deleteCount === undefined || (deleteCount > 0 && !recursive))"
            variant="danger"
            :modal-action="deleteFileOrFolder"
        >
            <div>
                <input
                    class="input input-sm w-full text-base-content/80!"
                    type="text"
                    :value="dir_file(deleteName).file"
                    disabled
                />
                <div v-if="deleteIsFolder" class="form-control mt-3">
                    <p v-if="deleteCount === undefined" class="text-sm text-base-content/70">
                        <span class="loading loading-spinner loading-xs" aria-hidden="true" />
                        {{ t('fileBrowser.loading') }}
                    </p>
                    <p v-else-if="deleteCount === 0" class="text-sm text-base-content/70">
                        {{ t('media.folderEmpty') }}
                    </p>
                    <fieldset v-else class="fieldset rounded-box w-full">
                        <label class="fieldset-label text-base-content">
                            <input v-model="recursive" type="checkbox" class="checkbox checkbox-error" />
                            {{ t('media.deleteContent', { count: deleteCount }, deleteCount) }}
                        </label>
                        <p v-if="!recursive" class="fieldset-label whitespace-normal">
                            {{ t('media.deleteContentNeeded') }}
                        </p>
                    </fieldset>
                </div>
            </div>
        </GenericModal>

        <GenericModal
            :show="showPreviewModal"
            :title="`${t('media.preview')}: ${previewName}`"
            :modal-action="closePlayer"
            :hide-buttons="true"
        >
            <div class="w-5xl max-w-full aspect-video">
                <VideoPlayer v-if="isVideo && previewSource" :src="previewSource.src" :type="previewSource.type" />
                <img v-else :src="previewUrl" class="img-fluid" :alt="previewName" />
            </div>
        </GenericModal>

        <GenericModal :show="showRenameModal" :title="t('media.rename')" :modal-action="renameFile">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">
                    {{ renameIsFolder ? t('media.foldername') : t('media.newFile') }}
                </legend>
                <input v-model="renameNewName" type="text" class="input input-sm w-full" />
            </fieldset>
        </GenericModal>

        <GenericModal :show="showCreateModal" :title="t('media.createFolder')" :modal-action="createFolder">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('media.foldername') }}</legend>
                <input v-model="folderName.name" type="text" class="input input-sm w-full" />
            </fieldset>
        </GenericModal>

        <GenericModal
            :show="showUploadModal"
            :title="t('media.upload')"
            :confirm-label="t('media.uploadStart')"
            :confirm-disabled="uploading || !inputFiles.length"
            :modal-action="uploadFiles"
        >
            <div class="w-175 max-w-full">
                <input
                    ref="fileInputName"
                    type="file"
                    class="file-input w-full"
                    :accept="extensions"
                    multiple
                    :disabled="uploading"
                    @change="onFileChange"
                />
                <p v-if="!inputFiles.length" class="mt-2 text-sm text-base-content/70">
                    {{ t('media.uploadPick', { folder: mediaStore.folderTree.source || '/' }) }}
                </p>
                <p v-else-if="!uploading && !uploadTask" class="mt-2 text-sm text-base-content/70">
                    {{ t('media.uploadReady', { count: inputFiles.length }, inputFiles.length) }}
                </p>

                <template v-if="uploading || uploadTask">
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('media.current') }}:</legend>
                        <progress class="progress progress-accent" :value="currentProgress" max="100" />
                    </fieldset>

                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">
                            {{ t('media.overall') }} ({{ currentNumber }}/{{ inputFiles.length }}):
                        </legend>
                        <progress class="progress progress-accent" :value="overallProgress" max="100" />
                    </fieldset>

                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('media.uploading') }}</legend>
                        <input
                            v-model="uploadTask"
                            type="text"
                            class="input input-sm w-full text-base-content/70"
                            disabled
                        />
                    </fieldset>
                </template>
            </div>
        </GenericModal>

        <FileBrowserModal
            :show="Boolean(moving)"
            :initial-path="mediaStore.folderTree.source"
            mode="directory"
            path-format="relative"
            :load="loadFolders"
            @select="moveTo"
            @close="moving = undefined"
        />
    </div>
</template>
