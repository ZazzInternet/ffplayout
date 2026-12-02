<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useConfig } from '@/stores/config'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { authFetch } from '@/composables/authFetch'
import { useOutputLabels } from '@/composables/useOutputLabels'
import OutputEditor from './OutputEditor.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import UnsavedBar from './UnsavedBar.vue'
import { usePlayoutForm } from '@/composables/usePlayoutForm'
import { isEqual } from 'es-toolkit/predicate'
const configStore = useConfig()
const authStore = useAuth()
const indexStore = useIndex()
const { t } = useI18n()
const { outputModeLabel, outputStatusLabel } = useOutputLabels()
const instances = computed(() =>
    [configStore.playout.output, ...(configStore.playout.outputs ?? [])].sort(
        (a, b) => Number(b.mode === 'moq') - Number(a.mode === 'moq'),
    ),
)
const newMode = ref<'hls' | 'stream' | 'desktop' | 'moq'>('stream')
const keys = new WeakMap<object, number>()
let nextKey = 0
function instanceKey(item: object) {
    if (!keys.has(item)) keys.set(item, ++nextKey)
    return keys.get(item)!
}
function runtime(output: PlayoutConfigExt['output']) {
    return configStore.outputs.find((item) => item.id === output.id && item.name === output.mode)
}
function addOutput() {
    if (instances.value.length >= 8 || (newMode.value === 'desktop' && !configStore.outputCodecs.desktop_available))
        return
    const item = JSON.parse(JSON.stringify(configStore.playout.output)) as PlayoutConfigExt['output']
    Object.assign(item, {
        id: 0,
        label: '',
        enabled: true,
        inherit_resolution: true,
        share_encoding: true,
        encoding_source_id: null,
        encoding_variant: '',
        public_moq: false,
        mode: newMode.value,
        protocol_options: {},
        muxer_options: {},
        metadata_options: {},
        audio_options: {},
        hls_variants: [],
    })
    item.hls_playlist_name = `stream_${Date.now()}`
    if (item.mode === 'stream') {
        item.stream_type = 'rtmp'
        item.stream_url = 'rtmp://127.0.0.1/live/stream'
    }
    if (item.mode === 'moq') {
        item.video_codec = 'libx264'
        item.audio_codec = 'aac'
        item.video_options = {
            preset: 'veryfast',
            tune: 'zerolatency',
            rate_control: 'crf',
            quality: '23',
            maxrate: '2400',
        }
    }
    configStore.playout.outputs.push(item)
}
function removeOutput(item: PlayoutConfigExt['output']) {
    const index = [configStore.playout.output, ...configStore.playout.outputs].indexOf(item)
    if (instances.value.length < 2) return
    if (index === 0) configStore.playout.output = configStore.playout.outputs.shift()!
    else configStore.playout.outputs.splice(index - 1, 1)
}
const form = usePlayoutForm(['output', 'outputs', 'program'], async (update) => {
    const id = configStore.channels[configStore.i]?.id
    const response = await authFetch<string>(`/api/control/${id}/process`, {
        method: 'POST',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify({ command: 'status' }),
    })

    if (response === 'active' && update.requires_restart) configStore.showRestartModal = true

    await configStore.getPlayoutOutputs()
})

/** The program format needs a new engine; outputs apply live where they can. */
const restartHint = computed(() =>
    configStore.playoutSaved.program && !isEqual(configStore.playout.program, configStore.playoutSaved.program)
        ? t('config.programRestartHint')
        : '',
)

/** Only one enabled HLS output is supported per channel. */
const hasEnabledHls = computed(() => instances.value.some((item) => item.enabled && item.mode === 'hls'))

/** A disabled output is kept but not validated; it stays folded until opened. */
const unfolded = ref(new Set<object>())

function toggleFold(item: object) {
    if (unfolded.value.has(item)) unfolded.value.delete(item)
    else unfolded.value.add(item)
}

const removing = ref<PlayoutConfigExt['output'] | null>(null)

function confirmRemove(confirmed: boolean) {
    const item = removing.value

    removing.value = null

    if (confirmed && item) removeOutput(item)
}

let statusTimer: ReturnType<typeof setTimeout> | undefined
let disposed = false
const retrying = ref(new Set<number>())
async function retryOutput(item: PlayoutConfigExt['output']) {
    if (retrying.value.has(item.id)) return
    retrying.value.add(item.id)
    try {
        const channel = configStore.channels[configStore.i]?.id
        await authFetch(`/api/playout/outputs/${channel}/${item.id}/retry`, { method: 'POST' })
        await configStore.getPlayoutOutputs()
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 3)
    } finally {
        retrying.value.delete(item.id)
    }
}
async function refreshStatus() {
    try {
        await configStore.getPlayoutOutputs()
    } catch {
        // A temporary API failure must not turn the last known state into "stopped".
    } finally {
        if (!disposed) statusTimer = setTimeout(refreshStatus, 5000)
    }
}
onMounted(refreshStatus)
onUnmounted(() => {
    disposed = true
    clearTimeout(statusTimer)
})
</script>
<template>
    <div class="w-full max-w-4xl pb-10">
        <div class="flex flex-wrap items-center gap-3 pt-3">
            <h1 class="page-title grow">{{ t('config.outputs') }}</h1>
            <button class="btn btn-sm" type="button" @click="configStore.getPlayoutOutputs()">
                {{ t('config.outputRefresh') }}
            </button>
        </div>
        <p class="my-5">{{ t('config.outputHelp') }}</p>
        <p class="text-sm mb-5">{{ t('config.outputSharingHelp') }}</p>
        <form @submit.prevent="form.save">
            <!-- The format every output starts from; outputs inherit it or scale it. -->
            <fieldset v-if="configStore.playout.program" class="fieldset mb-6 rounded-box border border-base-300 p-4">
                <legend class="fieldset-legend">
                    {{ t('config.programFormat') }}
                    <span class="badge badge-ghost badge-sm">{{ t('config.restartsChannel') }}</span>
                </legend>
                <div class="grid gap-3 sm:grid-cols-3">
                    <label v-for="field in ['width', 'height', 'fps'] as const" :key="field" class="fieldset">
                        <span class="fieldset-legend">{{
                            t(field === 'fps' ? 'config.frameRate' : `config.${field}`)
                        }}</span>
                        <input
                            v-model.number="configStore.playout.program[field]"
                            type="number"
                            min="1"
                            step="1"
                            required
                            class="input input-sm w-full"
                        />
                    </label>
                </div>
                <p class="text-sm">{{ t('config.programFormatHelp') }}</p>
            </fieldset>
            <div class="space-y-4">
                <section
                    v-for="item in instances"
                    :key="instanceKey(item)"
                    class="border border-base-300 rounded-box bg-base-100/40 p-4"
                >
                    <div class="flex flex-wrap items-center gap-3 mb-3">
                        <strong>{{ outputModeLabel(item.mode) }}</strong>
                        <input
                            v-model.trim="item.label"
                            :placeholder="t('config.outputName')"
                            :aria-label="t('config.outputName')"
                            maxlength="128"
                            class="input input-sm grow"
                        />
                        <label class="fieldset-label text-base-content"
                            ><input v-model="item.enabled" type="checkbox" class="checkbox checkbox-sm" />{{
                                t('config.enable')
                            }}</label
                        >
                        <button
                            v-if="!item.enabled"
                            type="button"
                            class="btn btn-sm btn-ghost"
                            :aria-expanded="unfolded.has(item)"
                            @click="toggleFold(item)"
                        >
                            <i :class="unfolded.has(item) ? 'bi-chevron-up' : 'bi-chevron-down'" aria-hidden="true" />
                            {{ t(unfolded.has(item) ? 'config.outputFold' : 'config.outputUnfold') }}
                        </button>
                        <button
                            type="button"
                            class="btn btn-sm btn-ghost text-error"
                            :disabled="instances.length < 2"
                            :title="instances.length < 2 ? t('config.outputLastOne') : ''"
                            @click="removing = item"
                        >
                            {{ t('config.outputRemove') }}
                        </button>
                    </div>
                    <p v-if="!item.enabled && !unfolded.has(item)" class="text-sm text-base-content/70">
                        {{ t('config.outputDisabledHelp') }}
                    </p>
                    <template v-else>
                        <p class="text-sm mb-3" role="status">
                            {{ t('config.outputRuntime') }}: {{ outputStatusLabel(runtime(item)?.runtime_status) }}
                            <span v-if="runtime(item)?.runtime_error" class="text-error">
                                — {{ runtime(item)?.runtime_error }}</span
                            >
                        </p>
                        <button
                            v-if="authStore.role !== 'user' && item.id > 0 && item.mode !== 'desktop'"
                            type="button"
                            class="btn btn-sm mb-3"
                            :disabled="
                                retrying.has(item.id) ||
                                !runtime(item)?.runtime_retryable ||
                                runtime(item)?.runtime_status !== 'failed'
                            "
                            @click="retryOutput(item)"
                        >
                            {{ t('config.outputRetry') }}
                        </button>
                        <p v-if="item.mode === 'moq'" class="text-sm mb-3">{{ t('config.moqPlayerPreviewHelp') }}</p>
                        <label v-if="item.mode === 'moq'" class="flex items-center gap-2 my-3">
                            <input v-model="item.public_moq" type="checkbox" class="checkbox checkbox-sm" />
                            {{ t('config.moqPublicPlayer') }}
                        </label>
                        <p v-if="item.mode === 'moq'" class="text-sm mb-3">{{ t('config.moqPublicPlayerHelp') }}</p>
                        <a
                            v-if="item.mode === 'moq' && item.public_moq"
                            :href="`/moq/player?channel=${configStore.channels[configStore.i]?.id}`"
                            target="_blank"
                            rel="noopener"
                            class="link inline-block mb-3"
                            >{{ t('config.previewOpen') }}</a
                        >
                        <OutputEditor :item="item" />
                    </template>
                </section>
            </div>
            <div class="flex flex-wrap gap-2 my-5">
                <select v-model="newMode" :aria-label="t('config.outputNewType')" class="select select-sm">
                    <option value="hls" :disabled="hasEnabledHls">
                        {{ t('config.outputModes.hls') }}
                        <template v-if="hasEnabledHls">({{ t('config.outputOneHls') }})</template>
                    </option>
                    <option value="stream">{{ t('config.outputModes.stream') }}</option>
                    <option
                        v-if="configStore.outputCodecs.desktop_available"
                        value="desktop"
                        :disabled="instances.some((item) => item.mode === 'desktop')"
                    >
                        {{ t('config.outputModes.desktop') }}
                    </option>
                    <option value="moq" :disabled="instances.some((item) => item.mode === 'moq')">
                        {{ t('config.outputModes.moq') }}
                        <template v-if="instances.some((item) => item.mode === 'moq')"
                            >({{ t('config.outputExists') }})</template
                        >
                    </option>
                </select>
                <button
                    type="button"
                    class="btn btn-sm"
                    :disabled="
                        instances.length >= 8 ||
                        (['desktop', 'moq'].includes(newMode) && instances.some((item) => item.mode === newMode)) ||
                        (newMode === 'hls' && hasEnabledHls)
                    "
                    @click="addOutput"
                >
                    {{ t('config.outputAdd') }}
                </button>
            </div>
            <p class="text-sm my-4">{{ t('config.outputRestartHelp') }}</p>
            <UnsavedBar
                :dirty="form.dirty.value"
                :saving="form.saving.value"
                :error="form.error.value"
                :restart-hint="restartHint"
                @save="form.save"
                @discard="form.discard"
            />
        </form>
    </div>
    <GenericModal
        :show="Boolean(removing)"
        :title="t('config.outputRemove')"
        :text="
            t('config.outputRemoveQuestion', { name: removing ? removing.label || outputModeLabel(removing.mode) : '' })
        "
        :confirm-label="t('config.outputRemove')"
        variant="danger"
        :modal-action="confirmRemove"
    />
    <GenericModal
        :title="t('config.restartTile')"
        :text="t(configStore.restartInterrupts ? 'config.restartText' : 'config.reloadText')"
        :show="configStore.showRestartModal"
        :modal-action="configStore.restart"
    />
</template>
