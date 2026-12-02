<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useIntervalFn } from '@vueuse/core'

import GenericModal from '@/components/utils/GenericModal.vue'
import IngestEditor from '@/components/media/IngestEditor.vue'

import { channelTime } from '@/composables/channelTime'
import { copyText } from '@/composables/copyText'
import { INGEST_EXTENSIONS, ingestLabel, ingestState, publishUrl, type IngestState } from '@/composables/ingest'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useIngest } from '@/stores/ingest'
import type { LiveInput } from '@/types/playout_config'

defineProps<{
    canManage: boolean
}>()

const { t, locale } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const ingest = useIngest()
const { format, formatRange } = channelTime(
    () => configStore.channelTimezone,
    () => locale.value,
)

const editorOpen = ref(false)
const editing = ref<LiveInput>()
const deleting = ref<LiveInput>()
const busyId = ref(0)
// States change as validity windows begin and end, without any request.
const now = ref(Date.now())

useIntervalFn(() => {
    now.value = Date.now()
}, 10_000)

const STATE_BADGES: Record<IngestState, string> = {
    open: 'badge-success',
    scheduled: 'badge-info',
    expired: 'badge-error badge-soft',
    disabled: 'badge-ghost',
}

const rows = computed(() =>
    ingest.inputs.map((input) => ({
        input,
        label: ingestLabel(input),
        state: ingestState(input, now.value),
        link: publishUrl(input, window.location.hostname),
    })),
)

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

function validity(input: LiveInput): string {
    if (input.valid_from && input.valid_until) return formatRange(input.valid_from, input.valid_until)
    if (input.valid_from) return t('ingest.validSince', { time: format(input.valid_from) })
    if (input.valid_until) return t('ingest.validTo', { time: format(input.valid_until) })

    return t('ingest.validAlways')
}

function create() {
    editing.value = undefined
    editorOpen.value = true
}

function edit(input: LiveInput) {
    editing.value = input
    editorOpen.value = true
}

async function copyLink(link: string) {
    const copied = await copyText(link)

    indexStore.msgAlert(copied ? 'success' : 'error', t(copied ? 'ingest.copied' : 'ingest.copyFailed'), 2)
}

async function extend(input: LiveInput, minutes: number) {
    if (busyId.value) return

    busyId.value = input.id

    try {
        await ingest.extend(input.id, minutes)
        indexStore.msgAlert('success', t('ingest.extended', { minutes }), 2)
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    } finally {
        busyId.value = 0
    }
}

async function confirmDelete(confirmed: boolean) {
    const input = deleting.value

    deleting.value = undefined

    if (!confirmed || !input) return

    try {
        await ingest.remove(input.id)
        indexStore.msgAlert('success', t('ingest.deleted'), 2)
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    }
}

defineExpose({ create })
</script>

<template>
    <div class="h-full">
        <div
            v-if="rows.length === 0 && !ingest.isLoading"
            class="flex h-full flex-col items-center justify-center gap-3 p-6 text-center"
        >
            <i class="bi-broadcast text-5xl text-base-content/40" aria-hidden="true" />
            <p class="max-w-md text-sm text-base-content/70">
                {{ canManage ? t('ingest.empty') : t('ingest.none') }}
            </p>
            <button v-if="canManage" class="btn btn-sm btn-primary" @click="create">
                <i class="bi-plus-lg" aria-hidden="true" />
                {{ t('ingest.new') }}
            </button>
        </div>

        <table v-else class="table table-zebra">
            <thead class="sticky top-0 z-1 bg-base-100 text-base-content/70">
                <tr>
                    <th>{{ t('ingest.name') }}</th>
                    <th class="hidden lg:table-cell">{{ t('ingest.link') }}</th>
                    <th class="hidden sm:table-cell">{{ t('ingest.validity') }}</th>
                    <th class="hidden md:table-cell">{{ t('ingest.onAir') }}</th>
                    <th class="w-px text-right">{{ t('media.actions') }}</th>
                </tr>
            </thead>
            <tbody>
                <tr v-for="row in rows" :key="row.input.id" :class="row.state === 'expired' && 'opacity-70'">
                    <td>
                        <div class="flex items-center gap-2">
                            <i class="bi-broadcast shrink-0" aria-hidden="true" />
                            <span class="font-bold break-all">{{ row.label }}</span>
                        </div>
                        <div class="mt-1 flex flex-wrap items-center gap-1">
                            <span class="badge badge-sm" :class="STATE_BADGES[row.state]">
                                {{ t(`ingest.state.${row.state}`) }}
                            </span>
                            <span class="badge badge-sm badge-ghost">{{ row.input.backend.toUpperCase() }}</span>
                        </div>
                        <div class="mt-1 text-xs text-base-content/70 sm:hidden">{{ validity(row.input) }}</div>
                    </td>
                    <td class="hidden max-w-0 lg:table-cell lg:w-2/5">
                        <div class="flex items-center gap-1">
                            <code class="truncate font-mono text-xs" :title="row.link">{{ row.link }}</code>
                            <button
                                class="btn btn-ghost btn-xs shrink-0"
                                :title="t('ingest.copy')"
                                :aria-label="`${t('ingest.copy')}: ${row.label}`"
                                @click="copyLink(row.link)"
                            >
                                <i class="bi-clipboard" aria-hidden="true" />
                            </button>
                        </div>
                    </td>
                    <td class="hidden text-sm sm:table-cell">
                        <div>{{ validity(row.input) }}</div>
                        <div v-if="row.input.valid_until" class="mt-1 flex flex-wrap items-center gap-1">
                            <span class="text-xs text-base-content/60">{{ t('ingest.extend') }}</span>
                            <button
                                v-for="minutes in INGEST_EXTENSIONS"
                                :key="minutes"
                                class="btn btn-xs"
                                :disabled="busyId !== 0"
                                :aria-label="t('ingest.extendBy', { minutes, name: row.label })"
                                @click="extend(row.input, minutes)"
                            >
                                +{{ minutes }} min
                            </button>
                        </div>
                    </td>
                    <td class="hidden text-sm md:table-cell">
                        <i
                            :class="row.input.auto_takeover ? 'bi-lightning-charge-fill' : 'bi-list-ol'"
                            aria-hidden="true"
                        />
                        {{ t(row.input.auto_takeover ? 'ingest.modeOverrideShort' : 'ingest.modePlaylistShort') }}
                    </td>
                    <td class="text-right whitespace-nowrap">
                        <button
                            class="btn btn-ghost btn-xs lg:hidden"
                            :title="t('ingest.copy')"
                            :aria-label="`${t('ingest.copy')}: ${row.label}`"
                            @click="copyLink(row.link)"
                        >
                            <i class="bi-clipboard" aria-hidden="true" />
                        </button>
                        <template v-if="canManage">
                            <button
                                class="btn btn-ghost btn-xs"
                                :title="t('ingest.edit')"
                                :aria-label="`${t('ingest.edit')}: ${row.label}`"
                                @click="edit(row.input)"
                            >
                                <i class="bi-pencil-square" aria-hidden="true" />
                            </button>
                            <button
                                class="btn btn-ghost btn-xs opacity-50 hover:opacity-100 focus-visible:opacity-100"
                                :title="t('ingest.delete')"
                                :aria-label="`${t('ingest.delete')}: ${row.label}`"
                                @click="deleting = row.input"
                            >
                                <i class="bi-x-circle-fill" aria-hidden="true" />
                            </button>
                        </template>
                    </td>
                </tr>
            </tbody>
        </table>

        <IngestEditor :show="editorOpen" :input="editing" @close="editorOpen = false" />

        <GenericModal :show="Boolean(deleting)" :title="t('ingest.delete')" :modal-action="confirmDelete">
            <span>{{ t('ingest.deleteConfirm', { name: deleting ? ingestLabel(deleting) : '' }) }}</span>
        </GenericModal>
    </div>
</template>
