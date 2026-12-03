<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { useOutputLabels } from '@/composables/useOutputLabels'
import { outputVariantNames, updateVideoOption, videoChoiceDisabled } from '@/composables/outputEncoding'

import FieldNote from '@/components/config/FieldNote.vue'
import UnsavedBar from '@/components/config/UnsavedBar.vue'
import GenericModal from '@/components/utils/GenericModal.vue'

import { authFetch } from '@/composables/authFetch'
import { usePlayoutForm } from '@/composables/usePlayoutForm'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

const { t } = useI18n()
const { outputModeLabel, encoderSettingLabel, encoderChoiceLabel, codecLabel } = useOutputLabels()
const authStore = useAuth()
const configStore = useConfig()

const configuredOutputs = computed(() =>
    [configStore.playout.output, ...(configStore.playout.outputs ?? [])].filter((output) => output.id > 0),
)

const hlsVariants = computed(() => {
    const output = configuredOutputs.value.find(
        (output) => output.id === configStore.playout.recording.source_output_id,
    )
    if (!output || output.mode !== 'hls' || output.id !== configStore.playout.recording.source_output_id) return []

    return outputVariantNames(output)
})

const copyOutputs = computed(() => {
    const mode = configStore.playout.recording.source === 'hls_variant' ? 'hls' : 'stream'
    return configuredOutputs.value.filter(
        (output) => output.mode === mode || (mode === 'stream' && output.mode === 'moq'),
    )
})

const videoCodecs = computed(() => configStore.outputCodecs.recording.video)
const audioCodecs = computed(() => configStore.outputCodecs.recording.audio)
const newAudioOptionName = ref('')
const newAudioOptionValue = ref('')
const videoSettings = computed(
    () => videoCodecs.value.find((codec) => codec.name === configStore.playout.recording.video_codec)?.settings ?? [],
)
const audioUsesBitrate = computed(
    () =>
        audioCodecs.value.find((codec) => codec.name === configStore.playout.recording.audio_codec)?.uses_bitrate ??
        true,
)
function setRecordingVideoCodec() {
    const codec = videoCodecs.value.find((codec) => codec.name === configStore.playout.recording.video_codec)
    if (!codec) return
    configStore.playout.recording.video_options = Object.fromEntries(
        codec.settings.map((setting) => [setting.key, setting.default]),
    )
}

function setRecordingAudioCodec() {
    configStore.playout.recording.audio_options = {}
}

function setEncodingSource() {
    const recording = configStore.playout.recording
    if (recording.source === 'encode') return

    recording.source_output_id = copyOutputs.value[0]?.id ?? null
    if (recording.source === 'hls_variant') {
        recording.variant = hlsVariants.value[0] ?? ''
    }
}

function settingIsVisible(setting: EncoderSetting) {
    const condition = setting.visible_when
    return !condition || configStore.playout.recording.video_options[condition.key] === condition.value
}

function setVideoOption(key: string, value: string | number) {
    configStore.playout.recording.video_options = updateVideoOption(
        configStore.playout.recording.video_options,
        key,
        value,
    )
}

function setAudioOption(key: string, value: string | number) {
    configStore.playout.recording.audio_options = {
        ...configStore.playout.recording.audio_options,
        [key]: String(value),
    }
}

function addAudioOption() {
    const options = configStore.playout.recording.audio_options
    const key = newAudioOptionName.value.trim()
    const value = newAudioOptionValue.value.trim()
    if (!key || !value || key in options) return
    configStore.playout.recording.audio_options = { ...options, [key]: value }
    newAudioOptionName.value = ''
    newAudioOptionValue.value = ''
}

function renameAudioOption(previousKey: string, event: Event) {
    const input = event.target as HTMLInputElement
    const key = input.value.trim()
    const options = { ...configStore.playout.recording.audio_options }
    if (!key || (key !== previousKey && key in options)) {
        input.value = previousKey
        return
    }
    const value = options[previousKey]
    delete options[previousKey]
    options[key] = value
    configStore.playout.recording.audio_options = options
}

function removeAudioOption(key: string) {
    const options = { ...configStore.playout.recording.audio_options }
    delete options[key]
    configStore.playout.recording.audio_options = options
}

function eventValue(event: Event) {
    return (event.target as HTMLInputElement).value
}

const isGlobalAdmin = computed(() => authStore.role === 'global_admin')

/** 0 × 0 records at the program size; a size of its own needs both values. */
const programSize = computed(() => !configStore.playout.recording.width && !configStore.playout.recording.height)

function setProgramSize(useProgram: boolean) {
    const recording = configStore.playout.recording
    const program = configStore.playout.program ?? configStore.playout.output

    recording.width = useProgram ? 0 : program.width
    recording.height = useProgram ? 0 : program.height
}

const form = usePlayoutForm(['recording'], async (update) => {
    const id = configStore.channels[configStore.i]?.id
    const status = await authFetch<string>(`/api/control/${id}/process`, {
        method: 'POST',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify({ command: 'status' }),
    })

    if (status === 'active' && update.requires_restart) configStore.showRestartModal = true
})
</script>

<template>
    <div class="max-w-300 xs:pe-8">
        <h1 class="page-title">{{ t('config.recording') }}</h1>
        <form v-if="configStore.playout.recording" class="mt-10 max-w-3xl" @submit.prevent="form.save">
            <fieldset class="fieldset rounded-box border border-base-300 p-4">
                <label class="fieldset-label text-base-content">
                    <input v-model="configStore.playout.recording.enable" type="checkbox" class="checkbox" />
                    {{ t('config.recordingEnable') }}
                </label>
            </fieldset>

            <!-- Nothing below is read while recording is off. -->
            <p v-if="!configStore.playout.recording.enable" class="mt-3 text-sm text-base-content/70">
                {{ t('config.recordingOffHelp') }}
            </p>
            <div v-else class="mt-5 grid gap-4 sm:grid-cols-2">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingSource') }}</span>
                    <select
                        v-model="configStore.playout.recording.source"
                        class="select select-sm w-full"
                        @change="setEncodingSource"
                    >
                        <option
                            value="stream"
                            :disabled="
                                !configuredOutputs.some((output) => output.mode === 'stream' || output.mode === 'moq')
                            "
                        >
                            {{ t('config.recordingCurrentStream') }}
                        </option>
                        <option
                            value="hls_variant"
                            :disabled="!configuredOutputs.some((output) => output.mode === 'hls')"
                        >
                            {{ t('config.recordingHlsVariant') }}
                        </option>
                        <option value="encode">{{ t('config.recordingEncode') }}</option>
                    </select>
                </label>
                <label v-if="configStore.playout.recording.source !== 'encode'" class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingSourceOutput') }}</span>
                    <select
                        v-model.number="configStore.playout.recording.source_output_id"
                        class="select select-sm w-full"
                    >
                        <option :value="null" disabled>{{ t('config.recordingSelectOutput') }}</option>
                        <option v-for="output in copyOutputs" :key="output.id" :value="output.id">
                            {{ output.label || outputModeLabel(output.mode) }} #{{ output.id }}
                            <template v-if="!output.enabled">({{ t('config.outputEncodesForRecording') }})</template>
                        </option>
                    </select>
                </label>
                <label v-if="configStore.playout.recording.source === 'hls_variant'" class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingHlsVariant') }}</span>
                    <select v-model="configStore.playout.recording.variant" class="select select-sm w-full">
                        <option v-for="variant in hlsVariants" :key="variant" :value="variant">{{ variant }}</option>
                    </select>
                </label>
                <template v-if="configStore.playout.recording.source === 'encode'">
                    <label class="fieldset">
                        <span class="fieldset-legend">{{ t('config.videoCodec') }}</span>
                        <select
                            v-model="configStore.playout.recording.video_codec"
                            class="select select-sm w-full"
                            @change="setRecordingVideoCodec"
                        >
                            <option v-for="codec in videoCodecs" :key="codec.name" :value="codec.name">
                                {{ codecLabel(codec) }}
                            </option>
                        </select>
                    </label>
                    <label class="fieldset">
                        <span class="fieldset-legend">{{ t('config.audioCodec') }}</span>
                        <select
                            v-model="configStore.playout.recording.audio_codec"
                            class="select select-sm w-full"
                            @change="setRecordingAudioCodec"
                        >
                            <option v-for="codec in audioCodecs" :key="codec.name" :value="codec.name">
                                {{ codecLabel(codec) }}
                            </option>
                        </select>
                    </label>
                    <template v-for="setting in videoSettings" :key="setting.key">
                        <label v-if="settingIsVisible(setting)" class="fieldset">
                            <span class="fieldset-legend">{{ encoderSettingLabel(setting) }}</span>
                            <select
                                v-if="setting.kind === 'select'"
                                :value="configStore.playout.recording.video_options[setting.key] ?? setting.default"
                                class="select select-sm w-full"
                                @change="setVideoOption(setting.key, eventValue($event))"
                            >
                                <option
                                    v-for="choice in setting.choices"
                                    :key="choice.value"
                                    :value="choice.value"
                                    :disabled="
                                        videoChoiceDisabled(
                                            setting.key,
                                            choice.value,
                                            configStore.playout.recording.video_options,
                                        )
                                    "
                                >
                                    {{ encoderChoiceLabel(choice) }}
                                </option>
                            </select>
                            <input
                                v-else
                                :value="configStore.playout.recording.video_options[setting.key] ?? setting.default"
                                type="number"
                                :min="setting.minimum ?? undefined"
                                :max="setting.maximum ?? undefined"
                                step="1"
                                class="input input-sm w-full"
                                @input="setVideoOption(setting.key, eventValue($event))"
                            />
                        </label>
                    </template>
                    <!-- The size is the program's, or both width and height of its own. -->
                    <label class="fieldset-label text-sm text-base-content sm:col-span-2">
                        <input
                            :checked="programSize"
                            type="checkbox"
                            class="checkbox checkbox-sm"
                            @change="setProgramSize(($event.target as HTMLInputElement).checked)"
                        />
                        {{ t('config.recordingProgramSize') }}
                    </label>
                    <template v-if="!programSize">
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.width') }}</span>
                            <input
                                v-model.number="configStore.playout.recording.width"
                                type="number"
                                min="2"
                                step="2"
                                required
                                class="input input-sm w-full"
                            />
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.height') }}</span>
                            <input
                                v-model.number="configStore.playout.recording.height"
                                type="number"
                                min="2"
                                step="2"
                                required
                                class="input input-sm w-full"
                            />
                        </label>
                    </template>
                    <label v-if="audioUsesBitrate" class="fieldset">
                        <span class="fieldset-legend">{{ t('config.audioBitrate') }}</span>
                        <input
                            v-model.number="configStore.playout.recording.audio_bitrate"
                            type="number"
                            min="1"
                            step="1"
                            class="input input-sm w-full"
                        />
                    </label>
                    <fieldset class="fieldset sm:col-span-2">
                        <legend class="fieldset-legend">{{ t('config.audioEncoderOptions') }}</legend>
                        <p class="fieldset-label items-baseline mb-2">{{ t('config.audioEncoderOptionsHelp') }}</p>
                        <div
                            v-for="[key, value] in Object.entries(configStore.playout.recording.audio_options)"
                            :key="key"
                            class="flex flex-wrap items-center gap-2 mb-2"
                        >
                            <input
                                :value="key"
                                type="text"
                                class="input input-sm w-48"
                                @change="renameAudioOption(key, $event)"
                            />
                            <input
                                :value="value"
                                type="text"
                                class="input input-sm grow"
                                @input="setAudioOption(key, eventValue($event))"
                            />
                            <button class="btn btn-sm btn-ghost" type="button" @click="removeAudioOption(key)">
                                {{ t('config.remove') }}
                            </button>
                        </div>
                        <div class="flex flex-wrap items-center gap-2">
                            <input
                                v-model="newAudioOptionName"
                                type="text"
                                class="input input-sm w-48"
                                :placeholder="t('config.audioOptionName')"
                            />
                            <input
                                v-model="newAudioOptionValue"
                                type="text"
                                class="input input-sm grow"
                                :placeholder="t('config.audioOptionValue')"
                            />
                            <button
                                class="btn btn-sm"
                                type="button"
                                :disabled="
                                    !newAudioOptionName.trim() ||
                                    !newAudioOptionValue.trim() ||
                                    newAudioOptionName.trim() in configStore.playout.recording.audio_options
                                "
                                @click="addAudioOption"
                            >
                                {{ t('config.addAudioOption') }}
                            </button>
                        </div>
                    </fieldset>
                </template>
                <label class="fieldset sm:col-span-2">
                    <span class="fieldset-legend">{{ t('config.recordingPath') }}</span>
                    <input
                        v-model.trim="configStore.playout.recording.path"
                        type="text"
                        class="input input-sm w-full"
                        :disabled="!isGlobalAdmin"
                    />
                    <FieldNote v-if="!isGlobalAdmin">{{ t('config.serverPathsGlobalAdmin') }}</FieldNote>
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingSegmentDuration') }}</span>
                    <input
                        v-model.number="configStore.playout.recording.segment_duration"
                        type="number"
                        min="30"
                        max="3600"
                        step="1"
                        class="input input-sm w-full"
                    />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingRetention') }}</span>
                    <input
                        v-model.number="configStore.playout.recording.retention_days"
                        type="number"
                        min="0"
                        step="1"
                        class="input input-sm w-full"
                    />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.recordingMinimumFreeSpace') }}</span>
                    <input
                        v-model.number="configStore.playout.recording.minimum_free_space_gb"
                        type="number"
                        min="0"
                        step="1"
                        class="input input-sm w-full"
                    />
                </label>
            </div>
            <UnsavedBar
                :dirty="form.dirty.value"
                :saving="form.saving.value"
                :error="form.error.value"
                :restart-hint="t('config.recordingRestartHint')"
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
