<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'

import GenericModal from '@/components/utils/GenericModal.vue'
import WebPageEditor from '@/components/media/WebPageEditor.vue'
import WebPageTestResult from '@/components/media/WebPageTestResult.vue'

import { useIndex } from '@/stores/index'
import { useWebPages } from '@/stores/webPages'

const props = defineProps<{
    channel: number
    canManage: boolean
}>()

const { t } = useI18n()
const indexStore = useIndex()
const webPages = useWebPages()

const editorOpen = ref(false)
const editing = ref<WebPage>()
const deleting = ref<WebPage>()
const tested = ref<{ page: WebPage; result: WebPageTest }>()

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

/** The host shows where a page comes from without the noise of a full URL. */
function host(url: string) {
    try {
        return new URL(url).host
    } catch {
        return url
    }
}

/** What is shown of the page behind its host. */
function path(url: string) {
    try {
        const { pathname, search } = new URL(url)

        return pathname === '/' && !search ? '' : pathname + search
    } catch {
        return ''
    }
}

function create() {
    editing.value = undefined
    editorOpen.value = true
}

function edit(page: WebPage) {
    editing.value = page
    editorOpen.value = true
}

async function test(page: WebPage) {
    if (webPages.testingId) return

    try {
        tested.value = { page, result: await webPages.test(props.channel, page) }
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    }
}

async function confirmDelete(confirmed: boolean) {
    const page = deleting.value

    deleting.value = undefined

    if (!confirmed || !page) return

    try {
        await webPages.remove(props.channel, page.id)
        indexStore.msgAlert('success', t('web.deleted'), 2)
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    }
}

defineExpose({ create })
</script>

<template>
    <div class="h-full">
        <div
            v-if="webPages.pages.length === 0 && !webPages.isLoading"
            class="flex h-full flex-col items-center justify-center gap-3 p-6 text-center"
        >
            <i class="bi-globe2 text-5xl text-base-content/40" aria-hidden="true" />
            <p class="max-w-md text-sm text-base-content/70">
                {{ canManage ? t('web.empty') : t('web.noPages') }}
            </p>
            <button v-if="canManage" class="btn btn-sm btn-primary" @click="create">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('web.newPage') }}
            </button>
        </div>

        <table v-else class="table table-zebra">
            <thead class="sticky top-0 z-1 bg-base-100 text-base-content/70">
                <tr>
                    <th>{{ t('web.name') }}</th>
                    <th class="hidden sm:table-cell">{{ t('web.url') }}</th>
                    <th class="hidden text-center md:table-cell">{{ t('web.stepCount') }}</th>
                    <th class="hidden text-center md:table-cell">{{ t('web.sound') }}</th>
                    <th class="hidden text-center lg:table-cell">{{ t('web.zoom') }}</th>
                    <th class="hidden text-center lg:table-cell">{{ t('web.prerollShort') }}</th>
                    <th v-if="canManage" class="w-px text-right">{{ t('media.actions') }}</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="page in webPages.pages" :key="page.id">
                    <td>
                        <div class="flex items-center gap-2">
                            <i class="bi-globe2 shrink-0" aria-hidden="true" />
                            <span class="font-bold break-all">{{ page.name }}</span>
                        </div>
                        <div class="mt-1 truncate text-xs text-base-content/70 sm:hidden">{{ host(page.url) }}</div>
                    </td>
                    <td class="hidden max-w-0 sm:table-cell sm:w-2/5">
                        <div class="truncate text-sm" :title="page.url">{{ host(page.url) }}</div>
                        <div class="truncate font-mono text-xs text-base-content/60" :title="page.url">
                            {{ path(page.url) }}
                        </div>
                    </td>
                    <td class="hidden text-center md:table-cell">{{ page.steps.length }}</td>
                    <td class="hidden text-center md:table-cell">
                        <i
                            :class="page.audio ? 'bi-volume-up-fill' : 'bi-volume-mute text-base-content/40'"
                            :title="t(page.audio ? 'web.soundOn' : 'web.soundOff')"
                            :aria-label="t(page.audio ? 'web.soundOn' : 'web.soundOff')"
                        />
                    </td>
                    <td class="hidden text-center lg:table-cell">{{ Math.round(page.zoom * 100) }}%</td>
                    <td class="hidden text-center lg:table-cell">{{ page.preroll }} s</td>
                    <td v-if="canManage" class="text-right whitespace-nowrap">
                        <button
                            class="btn btn-ghost btn-xs disabled:cursor-wait"
                            :title="t('web.test')"
                            :aria-label="`${t('web.test')}: ${page.name}`"
                            :disabled="webPages.testingId !== 0"
                            @click="test(page)"
                        >
                            <span
                                v-if="webPages.testingId === page.id"
                                class="loading loading-spinner loading-xs"
                                :aria-label="t('web.testing')"
                            />
                            <i v-else class="bi-play-fill" aria-hidden="true" />
                        </button>
                        <button
                            class="btn btn-ghost btn-xs"
                            :title="t('web.edit')"
                            :aria-label="`${t('web.edit')}: ${page.name}`"
                            @click="edit(page)"
                        >
                            <i class="bi-pencil-square" aria-hidden="true" />
                        </button>
                        <button
                            class="btn btn-ghost btn-xs opacity-50 hover:opacity-100 focus-visible:opacity-100"
                            :title="t('web.delete')"
                            :aria-label="`${t('web.delete')}: ${page.name}`"
                            @click="deleting = page"
                        >
                            <i class="bi-x-circle-fill" aria-hidden="true" />
                        </button>
                    </td>
                </tr>
            </tbody>
        </table>

        <WebPageEditor :show="editorOpen" :page="editing" :channel="channel" @close="editorOpen = false" />

        <GenericModal :show="Boolean(deleting)" :title="t('web.delete')" :modal-action="confirmDelete">
            <span>{{ t('web.deleteConfirm', { name: deleting?.name ?? '' }) }}</span>
        </GenericModal>

        <GenericModal
            :show="Boolean(tested)"
            :title="`${t('web.test')}: ${tested?.page.name ?? ''}`"
            :hide-buttons="true"
            :modal-action="() => (tested = undefined)"
        >
            <div class="w-5xl max-w-full">
                <WebPageTestResult v-if="tested" :result="tested.result" :name="tested.page.name" />
            </div>
        </GenericModal>
    </div>
</template>
