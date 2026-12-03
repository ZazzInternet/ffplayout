<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { isEqual } from 'es-toolkit/predicate'
import { useOutputLabels } from '@/composables/useOutputLabels'
import { useConfig } from '@/stores/config'
import { encodingOwner, outputVariantNames, updateVideoOption, videoChoiceDisabled } from '@/composables/outputEncoding'
import { selectHlsPackager } from '@/composables/outputHls'
const props = defineProps<{ item: PlayoutConfigExt['output'] }>()
const editedOutput = computed(() => props.item)
const output = computed(() => props.item.mode)
const usesEncodingSource = computed(() => props.item.encoding_source_id !== null)
const allOutputs = computed(() => [configStore.playout.output, ...configStore.playout.outputs])
const encodingSources = computed(() =>
    allOutputs.value.filter((candidate) => {
        // Borrowed encoding must be selected directly from its owning output.
        if (candidate.id <= 0 || candidate.encoding_source_id !== null) return false
        const owner = encodingOwner(candidate, allOutputs.value, props.item)
        if (!owner) return false
        return (
            codecOptions.value.video.some((codec) => codec.name === owner.video_codec) &&
            codecOptions.value.audio.some((codec) => codec.name === owner.audio_codec)
        )
    }),
)
const selectedSource = computed(() => encodingSources.value.find((item) => item.id === props.item.encoding_source_id))
const sourceVariants = computed(() => (selectedSource.value ? outputVariantNames(selectedSource.value) : []))
function changeEncodingSource() {
    editedOutput.value.encoding_variant = sourceVariants.value[0] ?? ''
    editedOutput.value.share_encoding = usesEncodingSource.value
}
const configStore = useConfig()
const { t } = useI18n()
const { outputModeLabel, encoderSettingLabel, encoderChoiceLabel, codecLabel } = useOutputLabels()
const newProtocolOptionName = ref('')
const newProtocolOptionValue = ref('')
const newMuxerOptionName = ref('')

/**
 * ffplayout manages the HLS segments itself, so only these muxer options are
 * accepted; the native packager takes fewer. Other outputs take any option
 * of their FFmpeg muxer.
 */
const HLS_MUXER_KEYS = {
    ffmpeg: ['hls_allow_cache', 'hls_base_url', 'hls_delete_threshold', 'hls_flags', 'hls_init_time'],
    native: ['hls_delete_threshold', 'hls_flags'],
} as const
const hlsMuxerKeys = computed(() =>
    output.value === 'hls'
        ? HLS_MUXER_KEYS[hlsPackager.value === 'native' ? 'native' : 'ffmpeg'].filter(
              (key) => !(key in editedOutput.value.muxer_options),
          )
        : undefined,
)
const newMuxerOptionValue = ref('')
const hlsPackager = computed({
    get: () => editedOutput.value.muxer_options.ffplayout_packager ?? 'ffmpeg',
    set(value: string) {
        editedOutput.value.muxer_options = selectHlsPackager(editedOutput.value.muxer_options, value)
    },
})
const hlsSegmentType = computed({
    get: () => editedOutput.value.muxer_options.hls_segment_type ?? '',
    set(value: string) {
        if (value) setMuxerOption('hls_segment_type', value)
        else removeMuxerOption('hls_segment_type')
    },
})
const visibleMuxerOptions = computed(() =>
    Object.entries(editedOutput.value.muxer_options).filter(
        ([key]) => key !== 'ffplayout_packager' && !(hlsPackager.value === 'native' && key === 'hls_segment_type'),
    ),
)

const newMetadataKey = ref('')
const newMetadataValue = ref('')
const newAudioOptionName = ref('')
const newAudioOptionValue = ref('')
interface HlsVariantRow {
    name: string
    width: string
    height: string
    videoBitrate: string
    audioBitrate: string
}

function parseHlsVariant(spec: string): HlsVariantRow {
    const [name = '', resolution = '', videoBitrate = '', audioBitrate = ''] = spec.split(':')
    const [width = '', height = ''] = resolution.split('x')

    return { name, width, height, videoBitrate, audioBitrate }
}

function serializeHlsVariant(row: HlsVariantRow): string {
    const base = `${row.name}:${row.width}x${row.height}:${row.videoBitrate}`
    return row.audioBitrate ? `${base}:${row.audioBitrate}` : base
}

const hlsVariants = computed<HlsVariantRow[]>({
    get() {
        return editedOutput.value.hls_variants.map(parseHlsVariant)
    },

    set(rows: HlsVariantRow[]) {
        editedOutput.value.hls_variants = rows.map(serializeHlsVariant)
    },
})

const codecOptions = computed<OutputCodecOptions>(() => {
    if (output.value === 'stream') {
        return configStore.outputCodecs[editedOutput.value.stream_type ?? 'rtmp']
    }

    if (output.value === 'moq') return configStore.outputCodecs.moq ?? { video: [], audio: [] }
    if (hlsPackager.value !== 'native') return configStore.outputCodecs.hls

    const hls = configStore.outputCodecs.hls_native ?? configStore.outputCodecs.hls
    const videoIds = hlsSegmentType.value === 'mpegts' ? ['h264'] : ['h264', 'hevc', 'av1']
    return {
        video: hls.video.filter((codec) => videoIds.includes(codec.codec_id)),
        audio: hls.audio.filter((codec) => codec.codec_id === 'aac'),
    }
})

const videoSettings = computed(
    () => codecOptions.value.video.find((codec) => codec.name === editedOutput.value.video_codec)?.settings ?? [],
)
const audioUsesBitrate = computed(
    () => codecOptions.value.audio.find((codec) => codec.name === editedOutput.value.audio_codec)?.uses_bitrate ?? true,
)

function settingIsVisible(setting: EncoderSetting): boolean {
    const condition = setting.visible_when
    return !condition || editedOutput.value.video_options[condition.key] === condition.value
}

/**
 * Older stored profiles have no `tune` or `rtc`; the encoder then runs
 * without them. They stay missing, so opening the page is no change, and
 * are shown as off rather than as the default for new outputs.
 */
const LEGACY_OFF: Record<string, string> = { tune: 'none', rtc: '0' }

/** Whether the output is stored with the codec it has now. */
const storedCodec = computed(() =>
    [configStore.playoutSaved.output, ...(configStore.playoutSaved.outputs ?? [])].some(
        (item) =>
            item &&
            item.id > 0 &&
            item.id === editedOutput.value.id &&
            item.video_codec === editedOutput.value.video_codec,
    ),
)

function videoOptionValue(setting: EncoderSetting) {
    return editedOutput.value.video_options?.[setting.key] ?? LEGACY_OFF[setting.key] ?? setting.default
}

function normalizeVideoOptions() {
    const current = editedOutput.value.video_options ?? {}
    const options: Record<string, string> = {}

    for (const setting of videoSettings.value) {
        const value = current[setting.key]

        if (value !== undefined) options[setting.key] = value
        else if (!(storedCodec.value && setting.key in LEGACY_OFF)) options[setting.key] = setting.default
    }

    if (!isEqual(options, current)) editedOutput.value.video_options = options
}

function setVideoOption(key: string, value: string | number) {
    editedOutput.value.video_options = updateVideoOption(editedOutput.value.video_options, key, value)
}

function setAudioCodec() {
    editedOutput.value.audio_options = {}
}

function setAudioOption(key: string, value: string | number) {
    editedOutput.value.audio_options = {
        ...editedOutput.value.audio_options,
        [key]: String(value),
    }
}

function addAudioOption() {
    const options = editedOutput.value.audio_options
    const key = newAudioOptionName.value.trim()
    const value = newAudioOptionValue.value.trim()
    if (!key || !value || key in options) return
    editedOutput.value.audio_options = { ...options, [key]: value }
    newAudioOptionName.value = ''
    newAudioOptionValue.value = ''
}

function renameAudioOption(previousKey: string, event: Event) {
    const input = event.target as HTMLInputElement
    const key = input.value.trim()
    const options = { ...editedOutput.value.audio_options }
    if (!key || (key !== previousKey && key in options)) {
        input.value = previousKey
        return
    }
    const value = options[previousKey]
    delete options[previousKey]
    options[key] = value
    editedOutput.value.audio_options = options
}

function removeAudioOption(key: string) {
    const options = { ...editedOutput.value.audio_options }
    delete options[key]
    editedOutput.value.audio_options = options
}

function addMuxerOption() {
    const options = editedOutput.value.muxer_options
    const key = newMuxerOptionName.value.trim()
    const value = newMuxerOptionValue.value.trim()
    if (!key || !value || key in options) {
        return
    }
    editedOutput.value.muxer_options = { ...options, [key]: value }
    newMuxerOptionName.value = ''
    newMuxerOptionValue.value = ''
}

function addProtocolOption() {
    const options = editedOutput.value.protocol_options
    const key = newProtocolOptionName.value.trim()
    const value = newProtocolOptionValue.value
    if (!key || !value.trim() || key in options) {
        return
    }
    editedOutput.value.protocol_options = { ...options, [key]: value }
    newProtocolOptionName.value = ''
    newProtocolOptionValue.value = ''
}

function renameProtocolOption(previousKey: string, event: Event) {
    const input = event.target as HTMLInputElement
    const key = input.value.trim()
    const options = { ...editedOutput.value.protocol_options }
    if (!key || (key !== previousKey && key in options)) {
        input.value = previousKey
        return
    }
    const value = options[previousKey]
    delete options[previousKey]
    options[key] = value
    editedOutput.value.protocol_options = options
}

function setProtocolOption(key: string, value: string) {
    editedOutput.value.protocol_options = {
        ...editedOutput.value.protocol_options,
        [key]: value,
    }
}

function removeProtocolOption(key: string) {
    const options = { ...editedOutput.value.protocol_options }
    delete options[key]
    editedOutput.value.protocol_options = options
}

function renameMuxerOption(previousKey: string, event: Event) {
    const input = event.target as HTMLInputElement
    const key = input.value.trim()
    const options = { ...editedOutput.value.muxer_options }
    if (!key || (key !== previousKey && key in options)) {
        input.value = previousKey
        return
    }
    const value = options[previousKey]
    delete options[previousKey]
    options[key] = value
    editedOutput.value.muxer_options = options
}

function setMuxerOption(key: string, value: string) {
    editedOutput.value.muxer_options = {
        ...editedOutput.value.muxer_options,
        [key]: value,
    }
}

function removeMuxerOption(key: string) {
    const options = { ...editedOutput.value.muxer_options }
    delete options[key]
    editedOutput.value.muxer_options = options
}

function addMetadata() {
    const metadata = editedOutput.value.metadata_options
    const key = newMetadataKey.value.trim()
    const value = newMetadataValue.value.trim()
    if (!key || !value || Object.hasOwn(metadata, key)) return
    editedOutput.value.metadata_options = { ...metadata, [key]: value }
    newMetadataKey.value = ''
    newMetadataValue.value = ''
}

function renameMetadata(previousKey: string, event: Event) {
    const input = event.target as HTMLInputElement
    const key = input.value.trim()
    const metadata = { ...editedOutput.value.metadata_options }
    if (!key || (key !== previousKey && Object.hasOwn(metadata, key))) {
        input.value = previousKey
        return
    }
    const value = metadata[previousKey]
    delete metadata[previousKey]
    metadata[key] = value
    editedOutput.value.metadata_options = metadata
}

function setMetadata(key: string, value: string) {
    editedOutput.value.metadata_options = {
        ...editedOutput.value.metadata_options,
        [key]: value,
    }
}

function removeMetadata(key: string) {
    const metadata = { ...editedOutput.value.metadata_options }
    delete metadata[key]
    editedOutput.value.metadata_options = metadata
}

function eventValue(event: Event): string {
    return (event.target as HTMLInputElement).value
}

watch(output, (mode) => {
    if (mode !== 'hls') hlsPackager.value = 'ffmpeg'
})

watch(
    () => [
        output.value,
        editedOutput.value.stream_type,
        editedOutput.value.video_codec,
        codecOptions.value,
        usesEncodingSource.value,
    ],
    () => {
        if (usesEncodingSource.value) return
        const video = codecOptions.value.video
        const audio = codecOptions.value.audio

        if (video.length > 0 && !video.some((codec) => codec.name === editedOutput.value.video_codec)) {
            editedOutput.value.video_codec = video[0].name
        }
        if (audio.length > 0 && !audio.some((codec) => codec.name === editedOutput.value.audio_codec)) {
            editedOutput.value.audio_codec = audio[0].name
            setAudioCodec()
        }
        normalizeVideoOptions()
    },
    { immediate: true },
)

function addHlsVariant() {
    hlsVariants.value = [
        ...hlsVariants.value,
        { name: '', width: '1280', height: '720', videoBitrate: '2500k', audioBitrate: '128k' },
    ]
}

function removeHlsVariant(index: number) {
    const rows = [...hlsVariants.value]
    rows.splice(index, 1)
    hlsVariants.value = rows
}

function updateHlsVariant(index: number, field: keyof HlsVariantRow, value: string) {
    const rows = [...hlsVariants.value]
    rows[index] = { ...rows[index], [field]: value }
    hlsVariants.value = rows
}
</script>
<template>
    <div>
        <div v-if="editedOutput.mode === 'stream'" class="grid gap-3 sm:grid-cols-2">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.streamType') }}</legend>
                <select v-model="editedOutput.stream_type" class="select select-sm w-full">
                    <option value="rtmp">RTMP</option>
                    <option value="srt">SRT</option>
                    <option value="udp">UDP</option>
                    <option value="custom">{{ t('config.custom') }}</option>
                </select>
            </fieldset>
            <fieldset v-if="editedOutput.stream_type === 'custom'" class="fieldset">
                <legend class="fieldset-legend">{{ t('config.streamFormat') }}</legend>
                <input
                    v-model="editedOutput.stream_format"
                    type="text"
                    class="input input-sm w-full"
                    placeholder="decklink"
                />
            </fieldset>
            <label class="fieldset">
                <span class="fieldset-legend">
                    {{ editedOutput.stream_type === 'custom' ? t('config.streamTarget') : t('config.streamUrl') }}
                </span>
                <!-- An enabled stream output cannot be saved without a target. -->
                <input
                    v-model.trim="editedOutput.stream_url"
                    :type="editedOutput.stream_type === 'custom' ? 'text' : 'url'"
                    class="input input-sm w-full"
                    :required="editedOutput.enabled"
                />
            </label>
        </div>
        <fieldset v-if="editedOutput.mode === 'desktop'" class="fieldset mt-2 rounded-box w-full">
            <label class="fieldset-label text-base-content">
                <input v-model="editedOutput.desktop_fullscreen" type="checkbox" class="checkbox" />
                {{ t('config.fullscreen') }}
            </label>
        </fieldset>

        <fieldset v-if="output !== 'desktop'" class="fieldset">
            <label class="fieldset">
                <span class="fieldset-legend">{{ t('config.encodingSource') }}</span>
                <select
                    v-model="editedOutput.encoding_source_id"
                    class="select select-sm w-full"
                    @change="changeEncodingSource"
                >
                    <option :value="null">{{ t('config.encodingOwn') }}</option>
                    <option
                        v-if="usesEncodingSource && !selectedSource"
                        :value="editedOutput.encoding_source_id"
                        disabled
                    >
                        {{ t('config.encodingSourceUnavailable') }}
                    </option>
                    <option v-for="source in encodingSources" :key="source.id" :value="source.id">
                        {{ source.label || `${outputModeLabel(source.mode)} #${source.id}` }}
                    </option>
                </select>
            </label>
            <label v-if="sourceVariants.length" class="fieldset">
                <span class="fieldset-legend">{{ t('config.sourceVariant') }}</span>
                <select v-model="editedOutput.encoding_variant" class="select select-sm w-full">
                    <option v-for="name in sourceVariants" :key="name" :value="name">{{ name }}</option>
                </select>
            </label>
            <p class="text-sm">{{ t('config.encodingSourceHelp') }}</p>
        </fieldset>
        <!-- A desktop output shows the program scaled to its window; the size is the window's. -->
        <fieldset v-if="!usesEncodingSource" class="fieldset">
            <legend class="fieldset-legend">
                {{ t(output === 'desktop' ? 'config.desktopWindowSize' : 'config.outputFormat') }}
            </legend>
            <label class="fieldset-label text-base-content">
                <input v-model="editedOutput.inherit_resolution" type="checkbox" class="checkbox checkbox-sm" />
                {{ t(output === 'desktop' ? 'config.desktopWindowProgram' : 'config.outputInheritResolution') }}</label
            >
            <p v-if="output === 'desktop'" class="fieldset-label whitespace-normal">
                {{ t(editedOutput.desktop_fullscreen ? 'config.desktopSizeFullscreen' : 'config.desktopSizeHelp') }}
            </p>
            <div v-if="!editedOutput.inherit_resolution" class="grid gap-3 sm:grid-cols-2">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.width') }}</span>
                    <input
                        v-model.number="editedOutput.width"
                        type="number"
                        min="1"
                        step="1"
                        class="input input-sm w-full"
                    />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.height') }}</span>
                    <input
                        v-model.number="editedOutput.height"
                        type="number"
                        min="1"
                        step="1"
                        class="input input-sm w-full"
                    />
                </label>
            </div>
        </fieldset>

        <fieldset
            v-if="!usesEncodingSource && (output === 'hls' || output === 'stream' || output === 'moq')"
            class="fieldset"
        >
            <legend class="fieldset-legend">{{ t('config.encodingSettings') }}</legend>
            <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.videoCodec') }}</span>
                    <select v-model="editedOutput.video_codec" class="select select-sm w-full">
                        <option v-for="codec in codecOptions.video" :key="codec.name" :value="codec.name">
                            {{ codecLabel(codec) }}
                        </option>
                    </select>
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.audioCodec') }}</span>
                    <select v-model="editedOutput.audio_codec" class="select select-sm w-full" @change="setAudioCodec">
                        <option v-for="codec in codecOptions.audio" :key="codec.name" :value="codec.name">
                            {{ codecLabel(codec) }}
                        </option>
                    </select>
                </label>
                <template v-for="setting in videoSettings" :key="setting.key">
                    <label v-if="settingIsVisible(setting)" class="fieldset">
                        <span class="fieldset-legend">{{ encoderSettingLabel(setting) }}</span>
                        <select
                            v-if="setting.kind === 'select'"
                            :value="videoOptionValue(setting)"
                            class="select select-sm w-full"
                            @change="setVideoOption(setting.key, eventValue($event))"
                        >
                            <option
                                v-for="choice in setting.choices"
                                :key="choice.value"
                                :value="choice.value"
                                :disabled="videoChoiceDisabled(setting.key, choice.value, editedOutput.video_options)"
                            >
                                {{ encoderChoiceLabel(choice) }}
                            </option>
                        </select>
                        <input
                            v-else
                            :value="videoOptionValue(setting)"
                            type="number"
                            :min="setting.minimum ?? undefined"
                            :max="setting.maximum ?? undefined"
                            step="1"
                            class="input input-sm w-full"
                            @input="setVideoOption(setting.key, eventValue($event))"
                        />
                    </label>
                </template>
                <label v-if="audioUsesBitrate" class="fieldset">
                    <span class="fieldset-legend">{{ t('config.audioBitrate') }}</span>
                    <input
                        v-model.number="editedOutput.audio_bitrate"
                        type="number"
                        min="1"
                        class="input input-sm w-full"
                    />
                </label>
            </div>
        </fieldset>

        <!-- What every HLS output has to set comes before the advanced options. -->
        <fieldset v-if="output === 'hls'" class="fieldset">
            <legend class="fieldset-legend">{{ t('config.hlsSettings') }}</legend>
            <label class="fieldset">
                <span class="fieldset-legend">{{ t('config.hlsPackager') }}</span>
                <select v-model="hlsPackager" class="select select-sm w-full">
                    <option value="ffmpeg">FFmpeg</option>
                    <option value="native">{{ t('config.hlsPackagerNative') }}</option>
                </select>
                <span v-if="hlsPackager === 'native'" class="fieldset-label">{{ t('config.hlsPackagerHelp') }}</span>
            </label>
            <label v-if="hlsPackager === 'native'" class="fieldset">
                <span class="fieldset-legend">{{ t('config.hlsSegmentType') }}</span>
                <select v-model="hlsSegmentType" class="select select-sm w-full">
                    <option value="">{{ t('config.hlsSegmentTypeAuto') }}</option>
                    <option value="mpegts">MPEG-TS (H.264)</option>
                    <option value="fmp4">fMP4 (H.264, HEVC, AV1)</option>
                </select>
            </label>
            <div class="grid gap-3 sm:grid-cols-3">
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.hlsPlaylistName') }}</span>
                    <input v-model.trim="editedOutput.hls_playlist_name" type="text" class="input input-sm w-full" />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.hlsSegmentDuration') }}</span>
                    <input
                        v-model.number="editedOutput.hls_segment_duration"
                        type="number"
                        min="1"
                        class="input input-sm w-full"
                    />
                </label>
                <label class="fieldset">
                    <span class="fieldset-legend">{{ t('config.hlsListSize') }}</span>
                    <input
                        v-model.number="editedOutput.hls_list_size"
                        type="number"
                        min="0"
                        class="input input-sm w-full"
                    />
                </label>
            </div>
            <p class="fieldset-label items-baseline">{{ t('config.outputParam') }}</p>
        </fieldset>

        <fieldset v-if="output === 'hls' && !usesEncodingSource" class="fieldset">
            <legend class="fieldset-legend">{{ t('config.hlsVariants') }}</legend>
            <p class="fieldset-label items-baseline mb-2">{{ t('config.hlsVariantsHelp') }}</p>

            <div v-for="(variant, index) in hlsVariants" :key="index" class="flex flex-wrap items-center gap-2 mb-2">
                <input
                    :value="variant.name"
                    @input="updateHlsVariant(index, 'name', ($event.target as HTMLInputElement).value)"
                    type="text"
                    :placeholder="t('config.variantName')"
                    class="input input-sm w-24"
                />
                <input
                    :value="variant.width"
                    @input="updateHlsVariant(index, 'width', ($event.target as HTMLInputElement).value)"
                    type="number"
                    :placeholder="t('config.width')"
                    class="input input-sm w-20"
                />
                <span>x</span>
                <input
                    :value="variant.height"
                    @input="updateHlsVariant(index, 'height', ($event.target as HTMLInputElement).value)"
                    type="number"
                    :placeholder="t('config.height')"
                    class="input input-sm w-20"
                />
                <input
                    :value="variant.videoBitrate"
                    @input="updateHlsVariant(index, 'videoBitrate', ($event.target as HTMLInputElement).value)"
                    type="text"
                    :placeholder="t('config.variantVideoBitrate')"
                    class="input input-sm w-32"
                />
                <input
                    :value="variant.audioBitrate"
                    @input="updateHlsVariant(index, 'audioBitrate', ($event.target as HTMLInputElement).value)"
                    type="text"
                    :placeholder="t('config.variantAudioBitrate')"
                    class="input input-sm w-32"
                />
                <button type="button" class="btn btn-sm btn-error btn-outline" @click="removeHlsVariant(index)">
                    {{ t('config.remove') }}
                </button>
            </div>

            <button type="button" class="btn btn-sm btn-outline mt-1" @click="addHlsVariant">
                {{ t('config.addHlsVariant') }}
            </button>
        </fieldset>

        <div v-if="output !== 'desktop'" class="collapse collapse-plus bg-base-100/40 border-2 border-base-100 my-4">
            <input
                type="checkbox"
                :checked="
                    (!usesEncodingSource && Object.keys(editedOutput.audio_options).length !== 0) ||
                    Object.keys(editedOutput.muxer_options).length !== 0 ||
                    Object.keys(editedOutput.metadata_options).length !== 0 ||
                    Object.keys(editedOutput.protocol_options).length !== 0
                "
                :aria-label="t('player.advanced')"
            />
            <div class="collapse-title font-semibold">{{ t('player.advanced') }}</div>
            <div class="collapse-content">
                <fieldset
                    v-if="!usesEncodingSource && (output === 'hls' || output === 'stream' || output === 'moq')"
                    class="fieldset"
                >
                    <legend class="fieldset-legend">{{ t('config.audioEncoderOptions') }}</legend>
                    <p class="fieldset-label items-baseline mb-2">{{ t('config.audioEncoderOptionsHelp') }}</p>
                    <div
                        v-for="[key, value] in Object.entries(editedOutput.audio_options)"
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
                                newAudioOptionName.trim() in editedOutput.audio_options
                            "
                            @click="addAudioOption"
                        >
                            {{ t('config.addAudioOption') }}
                        </button>
                    </div>
                </fieldset>

                <!-- MoQ sends packets without a muxer. -->
                <fieldset v-if="output === 'hls' || output === 'stream'" class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.muxerOptions') }}</legend>
                    <p class="fieldset-label items-baseline mb-2">{{ t('config.muxerOptionsHelp') }}</p>
                    <div
                        v-for="[key, value] in visibleMuxerOptions"
                        :key="key"
                        class="flex flex-wrap items-center gap-2 mb-2"
                    >
                        <input
                            :value="key"
                            type="text"
                            name="muxer_option_key"
                            class="input input-sm w-48"
                            :readonly="output === 'hls'"
                            @change="renameMuxerOption(key, $event)"
                        />
                        <input
                            :value="value"
                            type="text"
                            name="muxer_option_value"
                            class="input input-sm grow"
                            @input="setMuxerOption(key, eventValue($event))"
                        />
                        <button class="btn btn-sm btn-ghost" type="button" @click="removeMuxerOption(key)">
                            {{ t('config.remove') }}
                        </button>
                    </div>
                    <div class="flex flex-wrap items-center gap-2">
                        <select
                            v-if="hlsMuxerKeys"
                            v-model="newMuxerOptionName"
                            class="select select-sm w-48"
                            :aria-label="t('config.muxerOptionName')"
                            :disabled="!hlsMuxerKeys.length"
                        >
                            <option value="" disabled>{{ t('config.muxerOptionName') }}</option>
                            <option v-for="key in hlsMuxerKeys" :key="key" :value="key">{{ key }}</option>
                        </select>
                        <input
                            v-else
                            v-model="newMuxerOptionName"
                            type="text"
                            class="input input-sm w-48"
                            :placeholder="t('config.muxerOptionName')"
                        />
                        <input
                            v-model="newMuxerOptionValue"
                            type="text"
                            class="input input-sm grow"
                            :placeholder="t('config.muxerOptionValue')"
                        />
                        <button
                            class="btn btn-sm"
                            type="button"
                            :disabled="
                                !newMuxerOptionName.trim() ||
                                !newMuxerOptionValue.trim() ||
                                newMuxerOptionName.trim() in editedOutput.muxer_options
                            "
                            @click="addMuxerOption"
                        >
                            {{ t('config.addMuxerOption') }}
                        </button>
                    </div>
                    <p v-if="output === 'hls'" class="fieldset-label whitespace-normal mt-1">
                        {{ t(hlsPackager === 'native' ? 'config.hlsMuxerHelpNative' : 'config.hlsMuxerHelp') }}
                    </p>
                </fieldset>

                <!-- The native HLS packager writes no custom container metadata yet. -->
                <fieldset v-if="output === 'stream' || (output === 'hls' && hlsPackager !== 'native')" class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.outputMetadata') }}</legend>
                    <p class="fieldset-label items-baseline mb-2">{{ t('config.outputMetadataHelp') }}</p>
                    <div
                        v-for="[key, value] in Object.entries(editedOutput.metadata_options)"
                        :key="key"
                        class="flex flex-wrap items-center gap-2 mb-2"
                    >
                        <input
                            :value="key"
                            type="text"
                            class="input input-sm w-48"
                            @change="renameMetadata(key, $event)"
                        />
                        <input
                            :value="value"
                            type="text"
                            class="input input-sm grow"
                            @input="setMetadata(key, eventValue($event))"
                        />
                        <button class="btn btn-sm btn-ghost" type="button" @click="removeMetadata(key)">
                            {{ t('config.remove') }}
                        </button>
                    </div>
                    <div class="flex flex-wrap items-center gap-2">
                        <input
                            v-model="newMetadataKey"
                            type="text"
                            class="input input-sm w-48"
                            :placeholder="t('config.metadataKey')"
                        />
                        <input
                            v-model="newMetadataValue"
                            type="text"
                            class="input input-sm grow"
                            :placeholder="t('config.metadataValue')"
                        />
                        <button
                            class="btn btn-sm"
                            type="button"
                            :disabled="
                                !newMetadataKey.trim() ||
                                !newMetadataValue.trim() ||
                                Object.hasOwn(editedOutput.metadata_options, newMetadataKey.trim())
                            "
                            @click="addMetadata"
                        >
                            {{ t('config.addMetadata') }}
                        </button>
                    </div>
                </fieldset>

                <fieldset v-if="output === 'stream'" class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.protocolOptions') }}</legend>
                    <p class="fieldset-label items-baseline mb-2">{{ t('config.protocolOptionsHelp') }}</p>
                    <div
                        v-for="[key, value] in Object.entries(editedOutput.protocol_options)"
                        :key="key"
                        class="flex flex-wrap items-center gap-2 mb-2"
                    >
                        <input
                            :value="key"
                            type="text"
                            name="protocol_option_key"
                            class="input input-sm w-48"
                            @change="renameProtocolOption(key, $event)"
                        />
                        <input
                            :value="value"
                            type="text"
                            name="protocol_option_value"
                            class="input input-sm grow"
                            @input="setProtocolOption(key, eventValue($event))"
                        />
                        <button class="btn btn-sm btn-ghost" type="button" @click="removeProtocolOption(key)">
                            {{ t('config.remove') }}
                        </button>
                    </div>
                    <div class="flex flex-wrap items-center gap-2">
                        <input
                            v-model="newProtocolOptionName"
                            type="text"
                            class="input input-sm w-48"
                            :placeholder="t('config.protocolOptionName')"
                        />
                        <input
                            v-model="newProtocolOptionValue"
                            type="text"
                            class="input input-sm grow"
                            :placeholder="t('config.protocolOptionValue')"
                        />
                        <button
                            class="btn btn-sm"
                            type="button"
                            :disabled="
                                !newProtocolOptionName.trim() ||
                                !newProtocolOptionValue.trim() ||
                                newProtocolOptionName.trim() in editedOutput.protocol_options
                            "
                            @click="addProtocolOption"
                        >
                            {{ t('config.addProtocolOption') }}
                        </button>
                    </div>
                </fieldset>
            </div>
        </div>
    </div>
</template>
