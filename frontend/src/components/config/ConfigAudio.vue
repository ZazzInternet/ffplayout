<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useEventSource } from '@vueuse/core'
import { useI18n } from 'vue-i18n'

import UnsavedBar from '@/components/config/UnsavedBar.vue'
import GenericModal from '@/components/utils/GenericModal.vue'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { authFetch } from '@/composables/authFetch'
import { useMoqAudioMeters } from '@/composables/useMoqAudioMeters'
import { usePlayoutForm } from '@/composables/usePlayoutForm'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const channel = computed(() => configStore.channels[configStore.i]?.id)
const useMoq = computed(() =>
    [configStore.playoutSaved.output, ...(configStore.playoutSaved.outputs ?? [])].some(
        (output) => output?.enabled && output.mode === 'moq',
    ),
)
const { audioLevel: moqAudioLevel, loudness: moqLoudness } = useMoqAudioMeters(channel, useMoq)
const sseAudioLevel = ref<AudioLevel | null>(null)
const sseLoudness = ref<LiveLoudnessMetrics | null>(null)
const audioLevel = computed(() => (useMoq.value ? moqAudioLevel.value : sseAudioLevel.value))
const loudness = computed(() => (useMoq.value ? moqLoudness.value : sseLoudness.value))
const loudnessValue = computed(() => loudness.value?.short_term_lufs ?? loudness.value?.momentary_lufs)
const loudnessLabel = computed(() =>
    loudness.value?.short_term_lufs != null ? t('audio.shortTerm') : t('audio.momentary'),
)
const streamUrl = computed(() =>
    useMoq.value || channel.value === undefined
        ? undefined
        : `/data/event/${channel.value}?endpoint=playout&audio_meter=true&uuid=${authStore.uuid}`,
)

const {
    data,
    status: sseStatus,
    close,
} = useEventSource(streamUrl, [], {
    autoReconnect: { retries: -1, delay: 1000 },
})

watch(data, () => {
    if (useMoq.value || !data.value) return
    if (data.value === 'not running') {
        sseAudioLevel.value = null
        sseLoudness.value = null
        return
    }

    try {
        const status = JSON.parse(data.value) as PlayoutStatus
        sseAudioLevel.value = status.audio ?? null
        sseLoudness.value = status.loudness ?? null
    } catch {
        // The connection banner and keep-alive messages are not status JSON.
    }
})

watch(sseStatus, (status) => {
    if (status === 'OPEN') return
    sseAudioLevel.value = null
    sseLoudness.value = null
})

watch([channel, useMoq], () => {
    sseAudioLevel.value = null
    sseLoudness.value = null
})

onBeforeUnmount(close)

function meterPercent(value: number | null | undefined, floor = -60) {
    if (value == null) return 0
    return Math.min(100, Math.max(0, ((value - floor) / -floor) * 100))
}

function meterValue(value: number | null | undefined, unit: string) {
    return value == null ? '—' : `${value.toFixed(1)} ${unit}`
}

const form = usePlayoutForm(['audio'], async (update) => {
    if (!update.requires_restart) return

    const id = configStore.channels[configStore.i]?.id
    const status = await authFetch<string>(`/api/control/${id}/process`, {
        method: 'POST',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify({ command: 'status' }),
    })

    if (status === 'active') configStore.showRestartModal = true
})

/** Only switching the normalisation on or off needs a new engine; other values apply live. */
const restartHint = computed(() =>
    configStore.playoutSaved.audio &&
    configStore.playout.audio.loudness_scope !== configStore.playoutSaved.audio.loudness_scope
        ? t('audio.scopeRestart')
        : '',
)

type AudioKey = keyof PlayoutConfigExt['audio']

interface AudioField {
    key: AudioKey
    label: string
    min?: number
    max?: number
    step: number
    default: string
}

const mainFields: AudioField[] = [
    { key: 'compressor_ratio', label: 'audio.compressionRatio', min: 1, max: 10, step: 0.5, default: '3:1' },
    { key: 'pause_threshold_dbfs', label: 'audio.pauseThreshold', min: -90, max: -20, step: 1, default: '−55 dBFS' },
    { key: 'loudness_target_lufs', label: 'audio.targetLufs', step: 0.1, default: '−23 LUFS' },
    { key: 'loudness_true_peak_ceiling_dbtp', label: 'audio.truePeakCeiling', max: 0, step: 0.1, default: '−1 dBTP' },
    { key: 'loudness_max_gain_db', label: 'audio.maxGain', min: 0, step: 0.1, default: '+8 dB' },
    { key: 'loudness_max_attenuation_db', label: 'audio.maxAttenuation', max: 0, step: 0.1, default: '−12 dB' },
]

/** The fine-tuning, grouped by the stage of the processing it belongs to. */
const advancedGroups: { title: string; help: string; fields: AudioField[] }[] = [
    {
        title: 'audio.groupCompressor',
        help: 'audio.groupCompressorHelp',
        fields: [
            {
                key: 'compressor_threshold_dbfs',
                label: 'audio.compressorThreshold',
                min: -60,
                max: 0,
                step: 1,
                default: '−26 dBFS',
            },
            {
                key: 'compressor_attack_ms',
                label: 'audio.compressorAttack',
                min: 0.1,
                max: 50,
                step: 0.1,
                default: '5 ms',
            },
            {
                key: 'compressor_hold_ms',
                label: 'audio.compressorHold',
                min: 0,
                max: 2000,
                step: 0.1,
                default: '100 ms',
            },
            {
                key: 'compressor_release_ms',
                label: 'audio.compressorRelease',
                min: 10,
                max: 10000,
                step: 0.1,
                default: '1200 ms',
            },
            {
                key: 'compressor_strong_release_ms',
                label: 'audio.releaseAbove',
                min: 10,
                max: 10000,
                step: 0.1,
                default: '500 ms',
            },
            { key: 'compressor_knee_db', label: 'audio.compressorKnee', min: 0, max: 24, step: 0.1, default: '6 dB' },
        ],
    },
    {
        title: 'audio.groupPause',
        help: 'audio.groupPauseHelp',
        fields: [
            { key: 'pause_hold_ms', label: 'audio.pauseHold', min: 0, max: 5000, step: 0.1, default: '300 ms' },
            {
                key: 'pause_return_delay_ms',
                label: 'audio.pauseReturnDelay',
                min: 0,
                max: 30000,
                step: 0.1,
                default: '2000 ms',
            },
        ],
    },
    {
        title: 'audio.groupLeveler',
        help: 'audio.groupLevelerHelp',
        fields: [
            { key: 'loudness_dead_band_lu', label: 'audio.deadBand', min: 0, step: 0.1, default: '1 LU' },
            { key: 'loudness_silence_gate_lufs', label: 'audio.levelerGate', step: 0.1, default: '−60 LUFS' },
            { key: 'loudness_gain_up_db_per_second', label: 'audio.gainUp', min: 0, step: 0.1, default: '0.5 dB/s' },
            { key: 'loudness_gain_down_db_per_second', label: 'audio.gainDown', min: 0, step: 0.1, default: '2 dB/s' },
        ],
    },
    {
        title: 'audio.groupOutput',
        help: 'audio.groupOutputHelp',
        fields: [
            {
                key: 'loudness_output_max_correction_db',
                label: 'audio.outputMaxCorrection',
                min: 0,
                max: 12,
                step: 0.1,
                default: '±3 dB',
            },
            {
                key: 'loudness_output_gain_up_db_per_second',
                label: 'audio.outputCorrectionUp',
                min: 0,
                max: 5,
                step: 0.1,
                default: '0.1 dB/s',
            },
            {
                key: 'loudness_output_gain_down_db_per_second',
                label: 'audio.outputCorrectionDown',
                min: 0,
                max: 5,
                step: 0.05,
                default: '0.25 dB/s',
            },
        ],
    },
]
</script>

<template>
    <div class="w-full min-w-0 max-w-3xl xs:pe-8">
        <h1 class="page-title">{{ t('audio.title') }}</h1>
        <form v-if="configStore.playout" class="mt-8 w-full max-w-3xl" @submit.prevent="form.save">
            <section class="grid gap-4 sm:grid-cols-2" :aria-label="t('audio.metersLabel')">
                <div class="min-w-0 rounded-box border border-base-300 bg-base-200 p-4">
                    <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                        <h3 class="font-semibold">{{ t('audio.volumeMeter') }}</h3>
                        <span class="font-mono text-sm">{{ meterValue(audioLevel?.peak_db, 'dBFS') }}</span>
                    </div>
                    <div class="mt-3 h-3 overflow-hidden rounded-full bg-base-300">
                        <div
                            class="h-full bg-success transition-[width] duration-200"
                            :style="{ width: `${meterPercent(audioLevel?.peak_db)}%` }"
                        />
                    </div>
                    <p class="mt-2 text-sm text-base-content/70">RMS: {{ meterValue(audioLevel?.rms_db, 'dBFS') }}</p>
                </div>
                <div class="min-w-0 rounded-box border border-base-300 bg-base-200 p-4">
                    <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                        <h3 class="font-semibold">{{ t('audio.loudnessMeter') }}</h3>
                        <span class="font-mono text-sm"
                            >{{ loudnessLabel }}: {{ meterValue(loudnessValue, 'LUFS') }}</span
                        >
                    </div>
                    <div class="mt-3 h-3 overflow-hidden rounded-full bg-base-300">
                        <div
                            class="h-full bg-success transition-[width] duration-200"
                            :style="{ width: `${meterPercent(loudnessValue)}%` }"
                        />
                    </div>
                    <p class="mt-2 text-sm text-base-content/70">
                        {{ t('audio.integrated') }}: {{ meterValue(loudness?.integrated_lufs, 'LUFS') }} ·
                        {{ t('audio.truePeak') }}:
                        {{ meterValue(loudness?.true_peak_dbtp, 'dBTP') }}
                    </p>
                </div>
            </section>
            <label class="fieldset">
                <span class="fieldset-legend">{{ t('audio.volume') }}</span>
                <input
                    v-model.number="configStore.playout.audio.volume"
                    type="number"
                    min="0"
                    max="1.5"
                    step="0.001"
                    class="input input-sm w-36"
                />
                <span class="fieldset-label">{{ t('config.audioDefaultValue', { value: '1' }) }}</span>
            </label>
            <fieldset class="fieldset mt-5 rounded-box w-full">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('audio.normalizeScope') }}</span>
                    <select v-model="configStore.playout.audio.loudness_scope" class="select w-full">
                        <option value="all">{{ t('audio.scopeAll') }}</option>
                        <option value="live">{{ t('audio.scopeLive') }}</option>
                        <option value="off">{{ t('audio.scopeOff') }}</option>
                    </select>
                </label>
                <p class="fieldset-label items-baseline">
                    {{ t('audio.scopeHelp') }}
                </p>
            </fieldset>
            <div
                v-if="configStore.playout.audio.loudness_scope !== 'off'"
                class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3"
            >
                <label v-for="field in mainFields" :key="field.key" class="fieldset">
                    <span class="fieldset-legend">{{ t(field.label) }}</span>
                    <input
                        v-model.number="configStore.playout.audio[field.key]"
                        type="number"
                        :min="field.min"
                        :max="field.max"
                        :step="field.step"
                        class="input input-sm w-full"
                    />
                    <span class="fieldset-label">{{ t('config.audioDefaultValue', { value: field.default }) }}</span>
                </label>
            </div>
            <details
                v-if="configStore.playout.audio.loudness_scope !== 'off'"
                class="collapse collapse-plus bg-base-100/40 border-2 border-base-100 mt-4"
            >
                <summary class="collapse-title font-semibold">{{ t('player.advanced') }}</summary>
                <div class="collapse-content flex flex-col gap-5">
                    <section v-for="group in advancedGroups" :key="group.title">
                        <h3 class="font-semibold">{{ t(group.title) }}</h3>
                        <p class="text-xs text-base-content/70">{{ t(group.help) }}</p>
                        <div class="mt-1 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                            <label v-for="field in group.fields" :key="field.key" class="fieldset">
                                <span class="fieldset-legend">{{ t(field.label) }}</span>
                                <input
                                    v-model.number="configStore.playout.audio[field.key]"
                                    type="number"
                                    :min="field.min"
                                    :max="field.max"
                                    :step="field.step"
                                    class="input input-sm w-full"
                                />
                                <span class="fieldset-label">{{
                                    t('config.audioDefaultValue', { value: field.default })
                                }}</span>
                            </label>
                        </div>
                    </section>
                </div>
            </details>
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
        :title="t('config.restartTile')"
        :text="t(configStore.restartInterrupts ? 'config.restartText' : 'config.reloadText')"
        :show="configStore.showRestartModal"
        :modal-action="configStore.restart"
    />
</template>
