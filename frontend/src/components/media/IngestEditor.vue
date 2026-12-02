<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { cloneDeep } from 'es-toolkit/object'

import GenericModal from '@/components/utils/GenericModal.vue'

import { channelTime } from '@/composables/channelTime'
import { copyText } from '@/composables/copyText'
import { ingestSource, newIngest, optionsToText, publishUrl, textToOptions } from '@/composables/ingest'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useIngest } from '@/stores/ingest'
import type { LiveInput } from '@/types/playout_config'

const props = defineProps<{
    show: boolean
    /** The live input to edit; `undefined` creates a new one. */
    input?: LiveInput
}>()

const emit = defineEmits<{
    close: []
}>()

const { t, locale } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const ingest = useIngest()
const { toInput, fromInput } = channelTime(
    () => configStore.channelTimezone,
    () => locale.value,
)

const form = ref<LiveInput>(newIngest())
const options = ref('')
const demuxerOptions = ref('')
const saving = ref(false)
const generating = ref(false)
/** The address is generated; editing it by hand is on request. */
const editingIdentifier = ref(false)

const isNew = computed(() => !form.value.id)
const link = computed(() =>
    publishUrl({ ...form.value, options: textToOptions(options.value) }, window.location.hostname),
)
const validFrom = computed({
    get: () => toInput(form.value.valid_from),
    set: (value: string) => {
        form.value.valid_from = fromInput(value)
    },
})
const validUntil = computed({
    get: () => toInput(form.value.valid_until),
    set: (value: string) => {
        form.value.valid_until = fromInput(value)
    },
})
const windowInvalid = computed(
    () =>
        Boolean(form.value.valid_from && form.value.valid_until) &&
        Date.parse(form.value.valid_from ?? '') >= Date.parse(form.value.valid_until ?? ''),
)
const canSave = computed(
    () => !saving.value && !generating.value && !windowInvalid.value && Boolean(form.value.identifier),
)

watch(
    () => props.show,
    (show) => {
        if (!show) return

        form.value = props.input ? cloneDeep(props.input) : newIngest()
        options.value = optionsToText(form.value.options)
        demuxerOptions.value = optionsToText(form.value.demuxer_options)

        editingIdentifier.value = false

        if (!props.input) generateLink()
    },
    { immediate: true },
)

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

/** Replaces the address and its key; the previous link stops working once saved. */
async function generateLink() {
    if (generating.value) return

    generating.value = true

    try {
        const generated = await ingest.generateLink(form.value.backend)
        const kept = textToOptions(options.value)

        // The key of the other protocol must not stay behind as a stray option.
        delete kept.passphrase

        form.value.identifier = generated.identifier
        options.value = optionsToText({ ...kept, ...generated.options })
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 4)
    } finally {
        generating.value = false
    }
}

/**
 * A new protocol needs a new address. For a saved input the old link stops
 * working once saved, so that is asked first.
 */
function changeBackend(backend: LiveInput['backend']) {
    if (backend === form.value.backend) return

    if (!isNew.value && !window.confirm(t('ingest.protocolChangeQuestion'))) return

    form.value.backend = backend
    generateLink()
}

async function copyLink() {
    const copied = await copyText(link.value)

    indexStore.msgAlert(copied ? 'success' : 'error', t(copied ? 'ingest.copied' : 'ingest.copyFailed'), 2)
}

async function save() {
    if (!canSave.value) return

    saving.value = true

    try {
        await ingest.save({
            ...form.value,
            name: form.value.name.trim(),
            options: textToOptions(options.value),
            demuxer_options: textToOptions(demuxerOptions.value),
        })
        indexStore.msgAlert('success', t('ingest.saved'), 2)
        emit('close')
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 5)
    } finally {
        saving.value = false
    }
}

function close() {
    if (!saving.value) emit('close')
}
</script>

<template>
    <GenericModal
        :show="show"
        :title="isNew ? t('ingest.new') : t('ingest.editTitle', { name: input?.name ?? '' })"
        :hide-buttons="true"
        :modal-action="close"
    >
        <form class="w-[min(44rem,85vw)]" @submit.prevent="save">
            <p class="text-sm text-base-content/70">{{ t('ingest.help') }}</p>

            <div class="mt-3 grid gap-x-4 sm:grid-cols-[1fr_auto]">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('ingest.name') }}</span>
                    <input
                        v-model="form.name"
                        type="text"
                        class="input input-sm w-full"
                        maxlength="128"
                        :placeholder="t('ingest.namePlaceholder')"
                        required
                    />
                </label>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('ingest.protocol') }}</legend>
                    <div class="join">
                        <label
                            v-for="backend in ['rtmp', 'srt']"
                            :key="backend"
                            class="btn btn-sm join-item"
                            :class="form.backend === backend ? 'btn-active font-bold' : 'text-base-content/60'"
                        >
                            <input
                                :checked="form.backend === backend"
                                type="radio"
                                name="ingest-backend"
                                class="sr-only"
                                :value="backend"
                                @change="changeBackend(backend as LiveInput['backend'])"
                            />
                            {{ backend.toUpperCase() }}
                        </label>
                    </div>
                </fieldset>
            </div>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('ingest.link') }}</legend>
                <div class="join w-full">
                    <input
                        :value="generating ? '' : link"
                        type="text"
                        class="input input-sm join-item w-full min-w-0 font-mono"
                        :aria-label="t('ingest.link')"
                        readonly
                        @focus="($event.target as HTMLInputElement).select()"
                    />
                    <button
                        type="button"
                        class="btn btn-sm join-item"
                        :title="t('ingest.copy')"
                        :aria-label="t('ingest.copy')"
                        :disabled="generating || !form.identifier"
                        @click="copyLink"
                    >
                        <i class="bi-clipboard" aria-hidden="true" />
                    </button>
                    <button
                        type="button"
                        class="btn btn-sm join-item"
                        :aria-pressed="editingIdentifier"
                        @click="editingIdentifier = !editingIdentifier"
                    >
                        <i class="bi-pencil" aria-hidden="true" />
                        {{ t('ingest.editLink') }}
                    </button>
                    <button type="button" class="btn btn-sm join-item" :disabled="generating" @click="generateLink">
                        <span v-if="generating" class="loading loading-spinner loading-xs" />
                        <i v-else class="bi-shuffle" aria-hidden="true" />
                        {{ t('ingest.generate') }}
                    </button>
                </div>
                <label v-if="editingIdentifier" class="fieldset mt-1">
                    <span class="fieldset-legend">{{ t('config.liveListenerUrl') }}</span>
                    <input v-model="form.identifier" type="text" class="input input-sm w-full font-mono" required />
                    <span class="label text-wrap">{{ t('ingest.listenHelp') }}</span>
                </label>
                <span class="label text-wrap">{{ t(isNew ? 'ingest.linkHelp' : 'ingest.linkHelpExisting') }}</span>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('ingest.onAir') }}</legend>
                <label
                    v-for="mode in [false, true]"
                    :key="String(mode)"
                    class="flex cursor-pointer items-start gap-3 rounded-box border p-3"
                    :class="
                        form.auto_takeover === mode ? 'border-base-content/60 bg-base-200' : 'border-base-content/20'
                    "
                >
                    <input
                        v-model="form.auto_takeover"
                        type="radio"
                        name="ingest-mode"
                        class="radio radio-sm mt-0.5"
                        :value="mode"
                    />
                    <span>
                        <span class="block text-sm font-bold">
                            {{ t(mode ? 'ingest.modeOverride' : 'ingest.modePlaylist') }}
                        </span>
                        <span class="block text-sm text-base-content/70">
                            {{ t(mode ? 'ingest.modeOverrideHelp' : 'ingest.modePlaylistHelp') }}
                        </span>
                    </span>
                </label>
            </fieldset>

            <label class="fieldset-label mt-2 text-base-content">
                <input v-model="form.enabled" type="checkbox" class="toggle toggle-sm" />
                {{ t('ingest.enabled') }}
            </label>

            <fieldset class="fieldset" :disabled="!form.enabled">
                <legend class="fieldset-legend">{{ t('ingest.validity') }}</legend>
                <div class="grid gap-x-4 gap-y-2 sm:grid-cols-2">
                    <label>
                        <span class="label mb-1">{{ t('ingest.validFrom') }}</span>
                        <input v-model="validFrom" type="datetime-local" class="input input-sm w-full" />
                    </label>
                    <label>
                        <span class="label mb-1">{{ t('ingest.validUntil') }}</span>
                        <input
                            v-model="validUntil"
                            type="datetime-local"
                            class="input input-sm w-full"
                            :class="windowInvalid && 'input-error'"
                            :min="validFrom || undefined"
                        />
                    </label>
                </div>
                <span v-if="windowInvalid" class="label text-wrap text-error" role="alert">
                    {{ t('ingest.validityInvalid') }}
                </span>
                <span class="label text-wrap">
                    {{
                        form.enabled
                            ? t('ingest.validityHelp', { timezone: configStore.channelTimezone })
                            : t('ingest.validityInactive')
                    }}
                </span>
            </fieldset>

            <div class="collapse collapse-arrow mt-4 border border-base-content/20">
                <input type="checkbox" :aria-label="t('player.advanced')" />
                <div class="collapse-title text-sm font-bold">{{ t('player.advanced') }}</div>
                <div class="collapse-content">
                    <div class="grid gap-x-4 sm:grid-cols-2">
                        <!-- Priority decides between inputs that take over as soon as they connect. -->
                        <label v-if="form.auto_takeover" class="fieldset">
                            <span class="fieldset-legend">{{ t('config.liveListenerPriority') }}</span>
                            <input
                                v-model.number="form.priority"
                                type="number"
                                min="0"
                                max="100"
                                class="input input-sm w-full"
                                required
                            />
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.liveListenerIdleTimeout') }}</span>
                            <input
                                :value="form.idle_timeout_ms / 1000"
                                type="number"
                                min="0.1"
                                max="3600"
                                step="0.1"
                                class="input input-sm w-full"
                                required
                                @input="
                                    form.idle_timeout_ms = Math.max(
                                        1,
                                        Math.round(Number(($event.target as HTMLInputElement).value) * 1000),
                                    )
                                "
                            />
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.liveListenerOptions') }}</span>
                            <textarea
                                v-model="options"
                                rows="3"
                                class="textarea textarea-sm w-full font-mono"
                                :placeholder="form.backend === 'srt' ? 'latency=200000' : 'timeout=5'"
                            />
                            <span class="label text-wrap">{{
                                t(form.backend === 'srt' ? 'ingest.optionsHintSrt' : 'ingest.optionsHintRtmp')
                            }}</span>
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.liveDemuxerOptions') }}</span>
                            <textarea
                                v-model="demuxerOptions"
                                rows="3"
                                class="textarea textarea-sm w-full font-mono"
                                placeholder="analyzeduration=1000000"
                            />
                        </label>
                    </div>
                    <span class="label text-wrap">{{ t('ingest.optionsHelp') }}</span>
                    <p v-if="!isNew" class="mt-2 text-sm text-base-content/70">
                        {{ t('ingest.playlistSource') }}:
                        <code class="font-mono">{{ ingestSource(form.id) }}</code>
                    </p>
                </div>
            </div>

            <div class="mt-5 flex justify-end">
                <div class="join">
                    <button type="button" class="btn btn-sm join-item" :disabled="saving" @click="close">
                        {{ t('cancel') }}
                    </button>
                    <button type="submit" class="btn btn-sm btn-primary join-item" :disabled="!canSave">
                        <span v-if="saving" class="loading loading-spinner loading-xs" />
                        {{ t('config.save') }}
                    </button>
                </div>
            </div>
        </form>
    </GenericModal>
</template>
