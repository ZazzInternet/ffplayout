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

        <table v-else class="table table-zebra table-fixed">
            <tbody>
                <tr
                    v-for="page in webPages.pages"
                    :key="page.id"
                    class="grid grid-cols-[auto_112px] border-b border-base-content/20"
                >
                    <td class="flex min-w-0 items-center gap-2 px-2 py-1.5">
                        <i class="bi-globe2 shrink-0" aria-hidden="true" />
                        <span class="truncate" :title="page.name">{{ page.name }}</span>
                        <span class="hidden truncate text-xs text-base-content/50 sm:inline" :title="page.url">
                            {{ host(page.url) }}
                        </span>
                    </td>
                    <td class="flex items-center justify-end gap-1 px-2 py-1.5">
                        <button
                            v-if="canManage"
                            class="w-7 cursor-pointer disabled:cursor-wait"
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
                            v-if="canManage"
                            class="w-7 cursor-pointer"
                            :title="t('web.edit')"
                            :aria-label="`${t('web.edit')}: ${page.name}`"
                            @click="edit(page)"
                        >
                            <i class="bi-pencil-square" aria-hidden="true" />
                        </button>
                        <button
                            v-if="canManage"
                            class="w-7 cursor-pointer opacity-30 hover:opacity-100 focus-visible:opacity-100"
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
