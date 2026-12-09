<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

import GenericModal from '@/components/utils/GenericModal.vue'
import VideoEditor from '@/components/media/VideoEditor.vue'

import { stringFormatter } from '@/composables/helper'
import { useIndex } from '@/stores/index'
import { useVideoProjects } from '@/stores/videoProjects'

const props = defineProps<{
    channel: number
}>()

const { t, locale } = useI18n()
const { secToHMS } = stringFormatter()
const indexStore = useIndex()
const videos = useVideoProjects()

/** The editor is open: for a new video, or for the project in `editing`. */
const editorOpen = ref(false)
const editing = ref<VideoProject>()
const deleting = ref<VideoProject>()
/** Whether deleting a project also deletes the video made from it. */
const removeVideo = ref(false)

function money(amount: number) {
    return new Intl.NumberFormat(locale.value, { style: 'currency', currency: 'USD' }).format(amount)
}

function create() {
    editing.value = undefined
    editorOpen.value = true
}

function edit(project: VideoProject) {
    editing.value = project
    editorOpen.value = true
}

async function closeEditor() {
    editorOpen.value = false

    try {
        await videos.load(props.channel)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

/** What the list says about a project: its last render, or that none ran. */
function state(project: VideoProject): { label: string; badge: string } {
    if (project.render.state === 'rendering') return { label: t('video.state.rendering'), badge: 'badge-info' }
    if (project.render.state === 'failed') return { label: t('video.state.failed'), badge: 'badge-error' }
    if (project.output) return { label: t('video.state.ready'), badge: 'badge-success' }

    return { label: t('video.state.draft'), badge: 'badge-ghost' }
}

async function confirmDelete(confirmed: boolean) {
    const project = deleting.value

    deleting.value = undefined

    if (!confirmed || !project) return

    try {
        await videos.remove(props.channel, project.id, removeVideo.value && Boolean(project.output))
        indexStore.msgAlert('success', t('video.deleted'), 2)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    }
}

defineExpose({ create, editorOpen })
</script>

<template>
    <div class="h-full">
        <VideoEditor v-if="editorOpen" :channel="channel" :project="editing" @close="closeEditor" />

        <div
            v-else-if="videos.projects.length === 0 && !videos.isLoading"
            class="flex h-full flex-col items-center justify-center gap-3 p-6 text-center"
        >
            <i class="bi-camera-reels text-5xl text-base-content/40" aria-hidden="true" />
            <p class="max-w-md text-sm text-base-content/70">{{ t('video.empty') }}</p>
            <button class="btn btn-primary" @click="create">
                <i class="bi-magic" aria-hidden="true" />
                {{ t('video.new') }}
            </button>
        </div>

        <div v-else>
            <p class="border-b border-base-content/20 px-4 py-2 text-sm text-base-content/70">
                {{ t('video.costMonth') }}:
                <strong class="text-base-content">{{ money(videos.options.cost_month) }}</strong>
            </p>
            <table class="table table-zebra">
                <thead class="sticky top-0 z-1 bg-base-100 text-base-content/70">
                    <tr>
                        <th>{{ t('video.name') }}</th>
                        <th class="text-center">{{ t('video.length') }}</th>
                        <th class="text-center">{{ t('video.status') }}</th>
                        <th class="hidden text-right sm:table-cell">{{ t('video.costColumn') }}</th>
                        <th class="hidden md:table-cell">{{ t('video.file') }}</th>
                        <th class="w-px text-right">{{ t('media.actions') }}</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="project in videos.projects" :key="project.id">
                        <td>
                            <button class="flex items-center gap-2 text-left" @click="edit(project)">
                                <i class="bi-camera-reels shrink-0" aria-hidden="true" />
                                <span class="font-bold break-all">{{ project.name }}</span>
                            </button>
                        </td>
                        <td class="text-center whitespace-nowrap">{{ secToHMS(project.seconds) }}</td>
                        <td class="text-center">
                            <span class="badge badge-sm whitespace-nowrap" :class="state(project).badge">
                                {{ state(project).label }}
                            </span>
                        </td>
                        <td class="hidden text-right whitespace-nowrap sm:table-cell">{{ money(project.cost) }}</td>
                        <td class="hidden max-w-0 md:table-cell md:w-2/5">
                            <div class="truncate font-mono text-xs text-base-content/70" :title="project.output">
                                {{ project.output || '—' }}
                            </div>
                        </td>
                        <td class="text-right whitespace-nowrap">
                            <button
                                class="btn btn-ghost btn-xs"
                                :title="t('video.open')"
                                :aria-label="`${t('video.open')}: ${project.name}`"
                                @click="edit(project)"
                            >
                                <i class="bi-pencil-square" aria-hidden="true" />
                            </button>
                            <button
                                class="btn btn-ghost btn-xs opacity-50 hover:opacity-100 focus-visible:opacity-100"
                                :title="t('video.delete')"
                                :aria-label="`${t('video.delete')}: ${project.name}`"
                                :disabled="project.render.state === 'rendering'"
                                @click=";((removeVideo = false), (deleting = project))"
                            >
                                <i class="bi-x-circle-fill" aria-hidden="true" />
                            </button>
                        </td>
                    </tr>
                </tbody>
            </table>
        </div>

        <GenericModal
            :show="Boolean(deleting)"
            :title="t('video.delete')"
            :confirm-label="t('video.delete')"
            variant="danger"
            :modal-action="confirmDelete"
        >
            <div class="flex max-w-lg flex-col gap-3">
                <span>{{ t('video.deleteConfirm', { name: deleting?.name ?? '' }) }}</span>
                <template v-if="deleting?.output">
                    <label class="flex items-start gap-2">
                        <input v-model="removeVideo" type="radio" class="radio mt-0.5 radio-sm" :value="false" />
                        <span>
                            {{ t('video.keepVideo') }}
                            <span class="block font-mono text-xs break-all text-base-content/70">
                                {{ deleting.output }}
                            </span>
                        </span>
                    </label>
                    <label class="flex items-start gap-2">
                        <input v-model="removeVideo" type="radio" class="radio mt-0.5 radio-sm" :value="true" />
                        <span>
                            {{ t('video.removeVideo') }}
                            <span class="block text-xs text-warning">{{ t('video.removeVideoWarning') }}</span>
                        </span>
                    </label>
                </template>
            </div>
        </GenericModal>
    </div>
</template>
