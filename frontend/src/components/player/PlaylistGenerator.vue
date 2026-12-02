<script setup lang="ts">
import VirtualList from 'vue-virtual-sortable'
import dayjs from 'dayjs'

import { ref, nextTick } from 'vue'
import { useI18n } from 'vue-i18n'
import { useWindowSize } from '@vueuse/core'
import { isEqual } from 'es-toolkit/predicate'

import TimePicker from '@/components/utils/TimePicker.vue'

import { authFetch } from '@/composables/authFetch'
import { playlistOperations, stringFormatter } from '@/composables/helper'
import { randomId } from '@/composables/randomId'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'
import { useMedia } from '@/stores/media'
import { usePlaylist } from '@/stores/playlist'

const { t } = useI18n()
const { width } = useWindowSize({ initialWidth: 800 })
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const playlistStore = usePlaylist()

const { processPlaylist } = playlistOperations()
const { secToHMS } = stringFormatter()

const genGroup = ref({ name: 'genGroup', pull: 'clone', put: false })
const targetGroup = ref({ name: 'genGroup', pull: true, put: true })

const props = defineProps<{ close: () => unknown }>()

const advancedGenerator = ref(false)
const selectedFolders = ref([] as string[])
const generateFromAll = ref(false)
const simpleShuffle = ref(false)
/** Fill a set length by repeating the files; otherwise every file plays once. */
const limitLength = ref(false)
const totalLength = ref(3600)
/** Generated clips replace the playlist or go to its end. */
const mode = ref<'append' | 'replace'>('append')
// Blocks follow each other; their start is only computed for the request.
const template = ref({
    sources: [newBlock()],
} as Template)

function newBlock(): TemplateItem {
    return { uid: randomId(), start: '00:00:00', duration: '02:00:00', shuffle: false, paths: [] }
}

function setSelectedFolder(event: any, folder: string) {
    if (event.target.checked) {
        selectedFolders.value.push(folder)
    } else {
        const index = selectedFolders.value.indexOf(folder)

        if (index > -1) {
            selectedFolders.value.splice(index, 1)
        }
    }
}

function resetCheckboxes() {
    selectedFolders.value = []
    const checkboxes = document.getElementsByClassName('folder-check') as HTMLCollectionOf<HTMLInputElement>

    if (checkboxes) {
        for (const box of checkboxes) {
            box.checked = false
        }
    }
}

function addFolderToTemplate(event: any) {
    const n = event.newIndex

    const media = event.item
    const storagePath = configStore.channels[configStore.i]?.storage
    const navPath = mediaStore.folderCrumbs[mediaStore.folderCrumbs.length - 1]?.path
    const sourcePath = `${storagePath}/${navPath}/${media.name}`.replace(/\/[/]+/g, '/')
    event.item.path = sourcePath

    nextTick(() => {
        if (event.list.filter((item: any) => isEqual(item, event.item)).length > 1) {
            event.list.splice(n, 1)
        }
    })
}

function resetTemplate() {
    template.value.sources = []
}

function removeTemplate(item: TemplateItem) {
    const index = template.value.sources.indexOf(item)

    template.value.sources.splice(index, 1)
}

function addTemplate() {
    template.value.sources.push(newBlock())
}

/** The blocks with the start each has after the ones before it. */
function sequencedBlocks(): TemplateItem[] {
    let start = dayjs('2000-01-01T00:00:00')

    return template.value.sources.map((block) => {
        const length = dayjs(`2000-01-01T${block.duration}`)
        const item = { ...block, start: start.format('HH:mm:ss') }

        // The id only tells the blocks apart in the dialog.
        delete item.uid

        start = start.add(length.hour(), 'hour').add(length.minute(), 'minute').add(length.second(), 'second')

        return item
    })
}

async function generatePlaylist() {
    playlistStore.isLoading = true
    const body = {} as BodyObject

    if (selectedFolders.value.length > 0 && !generateFromAll.value) {
        body.paths = selectedFolders.value
    }

    if (advancedGenerator.value) {
        const blocks = sequencedBlocks()

        for (const item of blocks) {
            item.paths = item.paths
                .map((p) => (typeof p === 'string' ? p : p?.path))
                .filter((p) => typeof p === 'string')
        }

        body.template = { sources: blocks }
    } else {
        body.shuffle = simpleShuffle.value

        if (limitLength.value && totalLength.value > 0) body.length = totalLength.value
    }

    let generated = false

    await authFetch<PlaylistItem[]>(`/api/library/${configStore.channels[configStore.i]?.id}/generate`, {
        method: 'POST',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify(body),
    })
        .then((response) => {
            if (response.length === 0) {
                indexStore.msgAlert('warning', t('player.generateEmpty'), 4)
                return
            }

            const kept = mode.value === 'append' ? playlistStore.playlist : []

            playlistStore.playlist = processPlaylist([...kept, ...response], false)
            indexStore.msgAlert('success', t('player.generateDone', { count: response.length }, response.length), 2)
            generated = true
        })
        .catch((e: any) => {
            indexStore.msgAlert('error', e.data ? e.data : e, 4)
        })

    playlistStore.scrollToItem = true
    playlistStore.isLoading = false

    return generated
}

function cancel(close: () => unknown) {
    resetCheckboxes()
    resetTemplate()
    simpleShuffle.value = false
    close()
}

/** Generates, and closes once there is something to show. */
async function confirm(close: () => unknown) {
    if (await generatePlaylist()) cancel(close)
}
</script>
<template>
    <div class="z-50 fixed inset-0 flex justify-center bg-black/30 overflow-auto py-5">
        <div
            class="relative flex flex-col bg-base-100 w-200 min-w-75 max-w-[90vw] h-170 my-auto rounded-md p-5 shadow-xl"
        >
            <div class="font-bold text-lg">{{ t('player.generateProgram') }}</div>

            <div class="mt-3 min-h-0 flex-1 overflow-auto">
                <div role="tablist" class="tabs tabs-border">
                    <input
                        type="radio"
                        name="my_tabs_2"
                        role="tab"
                        class="tab"
                        :aria-label="t('player.simple')"
                        checked
                        @change="advancedGenerator = false"
                    />
                    <div role="tabpanel" class="tab-content w-full pt-3">
                        <div class="w-full">
                            <div class="grid">
                                <nav class="breadcrumbs px-3 pt-0">
                                    <ul>
                                        <li v-for="(crumb, index) in mediaStore.folderCrumbs" :key="index">
                                            <button
                                                v-if="
                                                    mediaStore.folderCrumbs.length > 1 &&
                                                    mediaStore.folderCrumbs.length - 1 > index
                                                "
                                                @click="mediaStore.getTree(crumb.path, true)"
                                            >
                                                <i class="bi-folder-fill me-1" />
                                                {{ crumb.text }}
                                            </button>
                                            <span v-else><i class="bi-folder-fill me-1" />{{ crumb.text }}</span>
                                        </li>
                                    </ul>
                                </nav>
                            </div>

                            <ul
                                class="h-118.75 border border-base-content/30 rounded-sm overflow-auto bg-base-300 m-1 py-1"
                            >
                                <li
                                    v-for="folder in mediaStore.folderList.folders"
                                    :key="folder.uid"
                                    class="even:bg-base-200 px-2 w-full"
                                >
                                    <div class="grid grid-cols-[auto_24px]">
                                        <button
                                            class="truncate text-left"
                                            @click="
                                                ;[
                                                    (selectedFolders = []),
                                                    mediaStore.getTree(
                                                        `/${mediaStore.folderList.source}/${folder.name}`.replace(
                                                            /\/[/]+/g,
                                                            '/',
                                                        ),
                                                        true,
                                                    ),
                                                ]
                                            "
                                        >
                                            <i class="bi-folder-fill" />
                                            {{ folder.name }}
                                        </button>
                                        <div v-if="!generateFromAll" class="text-center">
                                            <input
                                                class="checkbox checkbox-xs rounded"
                                                type="checkbox"
                                                @change="
                                                    setSelectedFolder(
                                                        $event,
                                                        `/${mediaStore.folderList.source}/${folder.name}`.replace(
                                                            /\/[/]+/g,
                                                            '/',
                                                        ),
                                                    )
                                                "
                                            />
                                        </div>
                                    </div>
                                </li>
                            </ul>
                        </div>
                    </div>

                    <input
                        type="radio"
                        name="my_tabs_2"
                        role="tab"
                        class="tab"
                        :aria-label="t('player.advanced')"
                        @change=";((advancedGenerator = true), resetCheckboxes())"
                    />
                    <div role="tabpanel" class="tab-content pt-3">
                        <div class="w-full">
                            <div class="grid grid-cols-[auto_48px] px-3 pt-0">
                                <nav class="breadcrumbs pt-0">
                                    <ul>
                                        <li v-for="(crumb, index) in mediaStore.folderCrumbs" :key="index">
                                            <button
                                                v-if="
                                                    mediaStore.folderCrumbs.length > 1 &&
                                                    mediaStore.folderCrumbs.length - 1 > index
                                                "
                                                @click="mediaStore.getTree(crumb.path, true)"
                                            >
                                                <i class="bi-folder-fill me-1" />
                                                {{ crumb.text }}
                                            </button>
                                            <span v-else><i class="bi-folder-fill me-1" />{{ crumb.text }}</span>
                                        </li>
                                    </ul>
                                </nav>
                                <div class="flex justify-end">
                                    <button
                                        type="button"
                                        class="btn btn-sm btn-primary"
                                        :title="t('player.addBlock')"
                                        @click="addTemplate()"
                                    >
                                        <i class="bi bi-folder-plus" />
                                    </button>
                                </div>
                            </div>
                            <div
                                class="h-118.75 border border-base-content/30 rounded-sm grid bg-base-300 m-1"
                                :class="width < 740 ? 'grid-cols-1' : 'grid-cols-[300px_auto]'"
                            >
                                <VirtualList
                                    id="genSource"
                                    v-model="mediaStore.folderList.folders"
                                    class="h-full py-1 border-base-content/30"
                                    :group="genGroup"
                                    :data-key="'uid'"
                                    :class="width < 740 ? 'h-60 border-b' : 'border-e'"
                                    chosen-class="cursor-grabbing"
                                    wrap-tag="ul"
                                    :sortable="false"
                                >
                                    <template #item="{ item }">
                                        <li
                                            :id="`folder-${item.uid}`"
                                            :key="item.uid"
                                            class="even:bg-base-200 cursor-grabbing px-2 w-full"
                                        >
                                            <button
                                                class="w-full truncate text-left"
                                                @click="
                                                    ;[
                                                        (selectedFolders = []),
                                                        mediaStore.getTree(
                                                            `/${mediaStore.folderList.source}/${item.name}`.replace(
                                                                /\/[/]+/g,
                                                                '/',
                                                            ),
                                                            true,
                                                        ),
                                                    ]
                                                "
                                            >
                                                <i class="bi-folder-fill" />
                                                {{ item.name }}
                                            </button>
                                        </li>
                                    </template>
                                </VirtualList>
                                <ul class="overflow-auto px-1 pb-1">
                                    <li
                                        v-for="(item, index) in template.sources"
                                        :key="item.uid ?? index"
                                        class="flex flex-col gap-1 justify-center items-center border border-base-content/30 rounded-sm mt-1 p-1"
                                    >
                                        <div class="w-full flex flex-wrap items-center gap-2">
                                            <span class="text-sm font-semibold">
                                                {{ t('player.block', { number: index + 1 }) }}
                                            </span>
                                            <label class="flex items-center gap-1 text-sm">
                                                {{ t('player.duration') }}
                                                <input
                                                    v-model="item.duration"
                                                    type="text"
                                                    class="input input-sm w-24 px-1 text-center"
                                                    pattern="([01]?[0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]"
                                                />
                                            </label>
                                            <label class="flex cursor-pointer items-center gap-2 text-sm">
                                                <input
                                                    v-model="item.shuffle"
                                                    type="checkbox"
                                                    class="checkbox checkbox-xs rounded"
                                                />
                                                {{ t('player.shuffle') }}
                                            </label>
                                        </div>

                                        <VirtualList
                                            v-model="item.paths"
                                            :group="targetGroup"
                                            :data-key="'uid'"
                                            class="w-full border border-base-content/30 rounded"
                                            :style="`height: ${item.paths ? item.paths.length * 23 + 31 : 300}px`"
                                            wrap-tag="ul"
                                            @drop="addFolderToTemplate"
                                        >
                                            <template #item="{ item }">
                                                <li
                                                    :id="`path-${item.uid}`"
                                                    :key="item.uid"
                                                    class="py-0 even:bg-base-200 px-2"
                                                >
                                                    <i class="bi-folder-fill" />
                                                    {{ item.name }}
                                                </li>
                                            </template>
                                        </VirtualList>

                                        <div class="w-full flex justify-end">
                                            <button
                                                type="button"
                                                class="btn btn-sm btn-ghost"
                                                :title="t('player.removeBlock')"
                                                :aria-label="t('player.removeBlock')"
                                                @click="removeTemplate(item)"
                                            >
                                                <i class="bi-trash" aria-hidden="true" />
                                            </button>
                                        </div>
                                    </li>
                                </ul>
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <div class="flex flex-wrap items-center justify-end gap-x-4 gap-y-2 pt-4">
                <template v-if="!advancedGenerator">
                    <label class="flex cursor-pointer items-center gap-2 text-sm">
                        <input
                            v-model="generateFromAll"
                            type="checkbox"
                            class="checkbox checkbox-xs rounded"
                            @change="resetCheckboxes()"
                        />
                        {{ t('player.allMedia') }}
                    </label>
                    <label class="flex cursor-pointer items-center gap-2 text-sm">
                        <input v-model="simpleShuffle" type="checkbox" class="checkbox checkbox-xs rounded" />
                        {{ t('player.shuffle') }}
                    </label>
                    <label class="flex cursor-pointer items-center gap-2 text-sm">
                        <input v-model="limitLength" type="checkbox" class="checkbox checkbox-xs rounded" />
                        {{ t('player.totalLength') }}
                    </label>
                    <TimePicker v-if="limitLength" v-model="totalLength" class="w-36" />
                    <span v-else class="text-xs text-base-content/60">{{ t('player.everyFileOnce') }}</span>
                </template>
            </div>
            <div class="flex flex-wrap items-center justify-end gap-x-4 gap-y-2 pt-3">
                <div v-if="playlistStore.playlist.length > 0" class="join">
                    <button
                        v-for="option in ['append', 'replace'] as const"
                        :key="option"
                        type="button"
                        class="btn btn-sm join-item"
                        :class="mode === option ? 'choice-on' : 'choice-off'"
                        :aria-pressed="mode === option"
                        @click="mode = option"
                    >
                        {{ t(`player.generate_${option}`) }}
                    </button>
                </div>
                <span v-if="mode === 'replace' && playlistStore.playlist.length > 0" class="text-xs text-warning">
                    {{
                        t('player.generateReplaces', {
                            count: playlistStore.playlist.length,
                            length: secToHMS(playlistStore.playlist.reduce((sum, item) => sum + item.out - item.in, 0)),
                        })
                    }}
                </span>
                <span class="flex-1" />
                <button type="button" class="btn btn-sm btn-ghost" @click="cancel(props.close)">
                    {{ t('cancel') }}
                </button>
                <button type="button" class="btn btn-sm btn-primary" @click="confirm(props.close)">
                    <i class="bi-magic" aria-hidden="true" />
                    {{ t('player.generateConfirm') }}
                </button>
            </div>
        </div>
    </div>
</template>
