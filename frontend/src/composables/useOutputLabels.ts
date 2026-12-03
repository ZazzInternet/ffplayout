import { useI18n } from 'vue-i18n'

const settingLabels: Record<string, string> = {
    Preset: 'preset',
    'Real-time mode': 'realTimeMode',
    Tune: 'tune',
    'Rate control': 'rateControl',
    Quality: 'quality',
    'Constant quality': 'constantQuality',
    'Global quality': 'globalQuality',
    'Constant QP': 'constantQp',
    'Maximum bitrate (kbit/s)': 'maxrate',
    'Encoding mode': 'mode',
    Speed: 'speed',
    'Row multithreading': 'rowMultithreading',
}

/** Common names of the formats, instead of FFmpeg's long descriptions. */
const formatNames: Record<string, string> = {
    h264: 'H.264',
    hevc: 'H.265 / HEVC',
    av1: 'AV1',
    vp8: 'VP8',
    vp9: 'VP9',
    mpeg2video: 'MPEG-2',
    mpeg4: 'MPEG-4',
    aac: 'AAC',
    opus: 'Opus',
    mp3: 'MP3',
    mp2: 'MP2',
    ac3: 'AC-3',
    eac3: 'E-AC-3',
    flac: 'FLAC',
    vorbis: 'Vorbis',
    pcm_s16le: 'PCM',
}

/** Who makes the hardware encoder, read from FFmpeg's name suffix. */
const hardwareVendors: [RegExp, string][] = [
    [/_nvenc$/, 'NVIDIA'],
    [/_qsv$/, 'Intel Quick Sync'],
    [/_vaapi$/, 'VA-API'],
    [/_amf$/, 'AMD'],
    [/_videotoolbox$/, 'Apple'],
    [/_v4l2m2m$/, 'V4L2'],
]

const choiceLabels: Record<string, string> = {
    'Good quality': 'goodQuality',
    Realtime: 'realtime',
    Automatic: 'automatic',
    Enabled: 'enabled',
    Disabled: 'disabled',
    'P1 (fastest)': 'p1Fastest',
    'P4 (default)': 'p4Default',
    'P7 (best quality)': 'p7BestQuality',
    '0 (slowest)': 'slowest',
    '8 (default)': 'defaultSpeed',
    '13 (fastest)': 'fastest',
    '12 (requires real-time mode)': 'preset12RealTime',
    '13 (requires real-time mode)': 'preset13RealTime',
}

/** Translate display text while retaining the encoder's actual option values. */
export function useOutputLabels() {
    const { t, te } = useI18n()

    function outputModeLabel(mode: string) {
        const key = `config.outputModes.${mode}`
        return te(key) ? t(key) : mode
    }

    function outputStatusLabel(status?: string | null) {
        const key = `config.outputStates.${status || 'unknown'}`
        return te(key) ? t(key) : t('config.outputStates.unknown')
    }

    function encoderSettingLabel(setting: EncoderSetting) {
        const key = settingLabels[setting.label]
        return key ? t(`config.encoderLabels.${key}`) : setting.label
    }

    function encoderChoiceLabel(choice: EncoderSettingChoice) {
        const key = choiceLabels[choice.label]
        return key ? t(`config.encoderChoices.${key}`) : choice.label
    }

    /** For example "H.264 · libx264" or "H.265 / HEVC · NVIDIA, hardware (hevc_nvenc)". */
    function codecLabel(codec: CodecOption) {
        const format = formatNames[codec.codec_id] ?? codec.codec_id.toUpperCase()

        if (!codec.hardware) return `${format} · ${codec.name}`

        const vendor = hardwareVendors.find(([pattern]) => pattern.test(codec.name))?.[1]

        return `${format} · ${vendor ? `${vendor}, ` : ''}${t('config.codecHardware')} (${codec.name})`
    }

    return { outputModeLabel, outputStatusLabel, encoderSettingLabel, encoderChoiceLabel, codecLabel }
}
