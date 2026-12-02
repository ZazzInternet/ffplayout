<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import FieldNote from '@/components/config/FieldNote.vue'
import UnsavedBar from '@/components/config/UnsavedBar.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import FileBrowserModal from '@/components/utils/FileBrowserModal.vue'

import { authFetch } from '@/composables/authFetch'
import { browseChannelPaths, type SelectionMode } from '@/composables/fileBrowser'
import { usePlayoutForm } from '@/composables/usePlayoutForm'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()

const logLevels = ['INFO', 'WARNING', 'ERROR']
const notificationLevels = ['INFO', 'WARNING', 'ERROR', 'FATAL']
const processingModes = ['playlist', 'folder'] as const

const form = usePlayoutForm(
    ['general', 'mail', 'notification', 'logging', 'processing', 'playlist', 'storage', 'task'],
    async (update) => {
        const id = configStore.channels[configStore.i]?.id
        const state = await authFetch<string>(`/api/control/${id}/process`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ command: 'status' }),
        })

        if (state === 'active' && update.requires_restart) configStore.showRestartModal = true

        await configStore.getPlayoutOutputs()
    },
)

const playout = computed(() => configStore.playout)
const isGlobalAdmin = computed(() => authStore.role === 'global_admin')
const playlistMode = computed(() => playout.value.processing.mode === 'playlist')

/**
 * How a playlist channel plays: by calendar from a local playlist folder, or
 * a fixed playlist from a file or an address. Only the second is bound to
 * the day and uses the playlist settings below.
 */
const playlistsPath = computed(() => configStore.channels[configStore.i]?.playlists ?? '')
const fixedPlaylist = computed(
    () => /^[a-z][a-z0-9+.-]*:\/\//i.test(playlistsPath.value) || /\.json$/i.test(playlistsPath.value),
)

/** Subtitles only reach HLS outputs. */
const hasHlsOutput = computed(() =>
    [playout.value.output, ...(playout.value.outputs ?? [])].some((output) => output?.enabled && output.mode === 'hls'),
)

/** Changes that need a new engine, said before saving. */
const restartHint = computed(() => {
    const now = playout.value.processing
    const saved = configStore.playoutSaved.processing

    if (!saved) return ''

    const subtitles = (['vtt_enable', 'vtt_dummy', 'vtt_name', 'vtt_language', 'vtt_default'] as const).some(
        (key) => now[key] !== saved[key],
    )

    return subtitles ? t('config.restartHintSubtitles') : ''
})

type PathField = 'vtt_dummy' | 'filler' | 'task'
const pathField = ref<PathField>()
const browserPath = computed(() => {
    switch (pathField.value) {
        case 'vtt_dummy':
            return playout.value.processing.vtt_dummy ?? ''
        case 'filler':
            return playout.value.storage.filler
        case 'task':
            return playout.value.task.path ?? ''
        default:
            return ''
    }
})
const browserMode = computed<SelectionMode>(() => (pathField.value === 'filler' ? 'both' : 'file'))
const browserExtensions = computed(() => {
    switch (pathField.value) {
        case 'vtt_dummy':
            return ['vtt']
        case 'filler':
            return playout.value.storage.extensions
        default:
            return undefined
    }
})

function loadPaths(path: string, initial: boolean, signal: AbortSignal) {
    const channel = configStore.channels[configStore.i]?.id
    if (!channel) throw new Error(t('error.notFound'))
    return browseChannelPaths(channel, path, initial, signal)
}

function selectPath(path: string) {
    switch (pathField.value) {
        case 'vtt_dummy':
            playout.value.processing.vtt_dummy = path
            break
        case 'filler':
            playout.value.storage.filler = path
            break
        case 'task':
            playout.value.task.path = path
            break
    }
}

watch(
    () => configStore.channels[configStore.i]?.id,
    () => {
        pathField.value = undefined
    },
)

const extensions = computed({
    get() {
        return playout.value.storage.extensions.join(',')
    },

    set(value: string) {
        playout.value.storage.extensions = value.replace(/\s/g, '').split(/,|;/)
    },
})

const formatIgnoreLines = computed({
    get() {
        return playout.value.logging.ignore_lines.join(';')
    },

    set(value) {
        playout.value.logging.ignore_lines = value.split(';')
    },
})
</script>
<template>
    <div class="max-w-300 xs:pe-8">
        <h1 class="page-title">{{ t('config.generalSettings') }}</h1>
        <form
            v-if="configStore.playout?.processing"
            class="mt-10 grid md:grid-cols-[180px_auto] gap-5"
            @submit.prevent="form.save"
        >
            <!-- How the channel plays decides which of the settings below apply. -->
            <div class="text-xl pt-3 md:text-right">{{ t('config.mode') }}:</div>
            <div class="md:pt-4">
                <div class="grid max-w-2xl gap-2 sm:grid-cols-2" role="radiogroup" :aria-label="t('config.mode')">
                    <label
                        v-for="mode in processingModes"
                        :key="mode"
                        class="flex cursor-pointer items-start gap-3 rounded-md border p-3"
                        :class="
                            playout.processing.mode === mode
                                ? 'border-base-content bg-base-200'
                                : 'border-base-content/20 hover:bg-base-200'
                        "
                    >
                        <input
                            v-model="playout.processing.mode"
                            type="radio"
                            class="radio radio-sm mt-0.5"
                            :value="mode"
                        />
                        <span>
                            <span class="block font-semibold">{{ t(`config.processingModes.${mode}`) }}</span>
                            <span class="block text-xs text-base-content/70">{{ t(`config.modeHelp_${mode}`) }}</span>
                        </span>
                    </label>
                </div>
                <FieldNote v-if="playlistMode">
                    {{ t(fixedPlaylist ? 'config.modeFixedPlaylist' : 'config.modeCalendar') }}
                    <RouterLink :to="{ name: 'configure-channel' }" class="link">{{
                        t('config.playlistsPathLink')
                    }}</RouterLink>
                </FieldNote>
            </div>

            <!-- Only a fixed playlist is bound to the broadcast day. -->
            <template v-if="playlistMode && fixedPlaylist">
                <div class="text-xl pt-3 md:text-right">{{ t('config.playlist') }}:</div>
                <div class="md:pt-4">
                    <p class="mb-2 whitespace-pre-line">{{ t('config.playlistFixedHelp') }}</p>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.dayStart') }}</legend>
                        <input
                            v-model="playout.playlist.day_start"
                            type="text"
                            name="day_start"
                            class="input input-sm w-full max-w-xs"
                            pattern="(([01]?[0-9]|2[0-4]):[0-5][0-9]:[0-5][0-9]|now|none)"
                        />
                        <p class="fieldset-label items-baseline">{{ t('config.playlistDayStart') }}</p>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.playlistLengthLabel') }}</legend>
                        <input
                            v-model="playout.playlist.length"
                            type="text"
                            name="length"
                            class="input input-sm w-full max-w-xs"
                            pattern="([01]?[0-9]|2[0-4]):[0-5][0-9]:[0-5][0-9]"
                        />
                        <p class="fieldset-label items-baseline">{{ t('config.playlistLength') }}</p>
                    </fieldset>
                    <fieldset class="fieldset mt-2 rounded-box w-full">
                        <label class="fieldset-label text-base-content">
                            <input v-model="playout.playlist.infinit" type="checkbox" class="checkbox" />
                            {{ t('config.playlistInfinitLabel') }}
                        </label>
                        <p class="fieldset-label items-baseline">{{ t('config.playlistInfinit') }}</p>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.stopThresholdLabel') }}</legend>
                        <input
                            v-model="playout.general.stop_threshold"
                            type="number"
                            min="3"
                            class="input input-sm w-full max-w-36"
                        />
                        <p class="fieldset-label items-baseline">{{ t('config.stopThreshold') }}</p>
                    </fieldset>
                </div>
            </template>

            <div class="text-xl pt-3 md:text-right">{{ t('config.storage') }}:</div>
            <div class="md:pt-4">
                <p class="mb-2 whitespace-pre-line">{{ t('config.storageHelp') }}</p>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.filler') }}</legend>
                    <div class="join w-full max-w-lg">
                        <input
                            v-model="playout.storage.filler"
                            type="text"
                            name="filler"
                            class="input input-sm join-item w-full min-w-0"
                        />
                        <button
                            type="button"
                            class="btn btn-sm join-item"
                            :title="t('fileBrowser.title')"
                            :aria-label="t('fileBrowser.title')"
                            @click="pathField = 'filler'"
                        >
                            <i class="bi-folder2-open" aria-hidden="true" />
                        </button>
                    </div>
                    <p class="fieldset-label items-baseline">{{ t('config.storageFiller') }}</p>
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.extensionsLabel') }}</legend>
                    <input v-model="extensions" type="text" name="extensions" class="input input-sm w-full max-w-lg" />
                    <p class="fieldset-label items-baseline">{{ t('config.storageExtension') }}</p>
                </fieldset>
                <fieldset class="fieldset mt-2 rounded-box w-full">
                    <label class="fieldset-label text-base-content">
                        <input v-model="playout.storage.shuffle" type="checkbox" class="checkbox" />
                        {{ t(playlistMode ? 'config.shuffleFiller' : 'config.shuffleFolder') }}
                    </label>
                    <p class="fieldset-label items-baseline">
                        {{ t(playlistMode ? 'config.shuffleFillerHelp' : 'config.shuffleFolderHelp') }}
                    </p>
                </fieldset>
            </div>

            <div class="text-xl pt-3 md:text-right">{{ t('config.subtitles') }}:</div>
            <div class="md:pt-4">
                <fieldset class="fieldset w-full" :disabled="!hasHlsOutput && !playout.processing.vtt_enable">
                    <label class="fieldset-label text-base-content">
                        <input v-model="playout.processing.vtt_enable" type="checkbox" class="checkbox" />
                        {{ t('config.enableVtt') }}
                        <span class="badge badge-ghost badge-sm">{{ t('config.restartsChannel') }}</span>
                    </label>
                    <p class="fieldset-label items-baseline">{{ t('config.processingVTTEnable') }}</p>
                </fieldset>
                <FieldNote v-if="!hasHlsOutput" tone="warning">
                    {{ t('config.subtitlesNeedHls') }}
                    <RouterLink :to="{ name: 'configure-outputs' }" class="link">{{
                        t('config.outputsLink')
                    }}</RouterLink>
                </FieldNote>

                <template v-if="playout.processing.vtt_enable">
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.vttDummy') }}</legend>
                        <div class="join w-full max-w-lg">
                            <input
                                v-model="playout.processing.vtt_dummy"
                                type="text"
                                name="vtt_dummy"
                                class="input input-sm join-item w-full min-w-0"
                            />
                            <button
                                type="button"
                                class="btn btn-sm join-item"
                                :title="t('fileBrowser.title')"
                                :aria-label="t('fileBrowser.title')"
                                @click="pathField = 'vtt_dummy'"
                            >
                                <i class="bi-folder2-open" aria-hidden="true" />
                            </button>
                        </div>
                        <p class="fieldset-label items-baseline">{{ t('config.processingVTTDummy') }}</p>
                    </fieldset>

                    <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.hlsSubtitleName') }}</span>
                            <input
                                v-model.trim="playout.processing.vtt_name"
                                type="text"
                                class="input input-sm w-full"
                            />
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.hlsSubtitleLanguage') }}</span>
                            <input
                                v-model.trim="playout.processing.vtt_language"
                                type="text"
                                class="input input-sm w-full"
                            />
                        </label>
                        <label class="fieldset">
                            <span class="fieldset-legend">{{ t('config.hlsSubtitleDefault') }}</span>
                            <input v-model="playout.processing.vtt_default" type="checkbox" class="toggle" />
                        </label>
                    </div>
                </template>
            </div>

            <div class="text-xl pt-3 md:text-right">{{ t('config.logging') }}:</div>
            <div class="md:pt-4">
                <p class="mb-2 whitespace-pre-line">{{ t('config.logHelp') }}</p>
                <div class="grid max-w-lg gap-3 sm:grid-cols-2">
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.ffmpegLevel') }}</legend>
                        <select v-model="playout.logging.ffmpeg_level" class="select select-sm w-full">
                            <option v-for="level in logLevels" :key="level" :value="level">{{ level }}</option>
                        </select>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.ingestLogLevel') }}</legend>
                        <select v-model="playout.logging.ingest_level" class="select select-sm w-full">
                            <option v-for="level in logLevels" :key="level" :value="level">{{ level }}</option>
                        </select>
                    </fieldset>
                </div>

                <!-- Silence is detected while playlists are validated, which folders are not. -->
                <fieldset v-if="playlistMode" class="fieldset mt-2 rounded-box w-full">
                    <label class="fieldset-label text-base-content">
                        <input v-model="playout.logging.detect_silence" type="checkbox" class="checkbox" />
                        {{ t('config.detectSilence') }}
                    </label>
                    <p class="fieldset-label items-baseline">{{ t('config.logDetect') }}</p>
                </fieldset>
                <fieldset class="fieldset">
                    <legend class="fieldset-legend">{{ t('config.ignoreLines') }}</legend>
                    <input v-model="formatIgnoreLines" type="text" class="input input-sm w-full max-w-full truncate" />
                    <p class="fieldset-label items-baseline">{{ t('config.logIgnore') }}</p>
                </fieldset>
            </div>

            <template v-if="playout.mail.show">
                <div class="text-xl pt-3 md:text-right">{{ t('config.mail') }}:</div>
                <div class="md:pt-4">
                    <p class="mb-2 whitespace-pre-line">{{ t('config.mailHelp') }}</p>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.mailSubject') }}</legend>
                        <input
                            v-model="playout.mail.subject"
                            type="text"
                            name="subject"
                            class="input input-sm w-full max-w-lg"
                        />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.mailRecipient') }}</legend>
                        <input
                            v-model="playout.mail.recipient"
                            type="text"
                            name="recipient"
                            class="input input-sm w-full max-w-lg"
                        />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.mailLevel') }}</legend>
                        <select v-model="playout.mail.mail_level" class="select select-sm w-full max-w-xs">
                            <option v-for="level in logLevels" :key="level" :value="level">{{ level }}</option>
                        </select>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.mailIntervalLabel') }}</legend>
                        <input
                            v-model="playout.mail.interval"
                            type="number"
                            min="30"
                            step="10"
                            class="input input-sm w-full max-w-36"
                        />
                        <p class="fieldset-label items-baseline">{{ t('config.mailInterval') }}</p>
                    </fieldset>
                </div>
            </template>

            <template v-if="playout.notification.show">
                <div class="text-xl pt-3 md:text-right">{{ t('config.notification') }}:</div>
                <div class="md:pt-4">
                    <p class="mb-2 whitespace-pre-line">{{ t('config.notificationHelp') }}</p>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.notificationTopic') }}</legend>
                        <input
                            v-model="playout.notification.topic"
                            type="text"
                            class="input input-sm w-full max-w-lg"
                        />
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.notificationLevel') }}</legend>
                        <select v-model="playout.notification.level" class="select select-sm w-full max-w-xs">
                            <option v-for="level in notificationLevels" :key="level" :value="level">{{ level }}</option>
                        </select>
                    </fieldset>
                    <fieldset class="fieldset">
                        <legend class="fieldset-legend">{{ t('config.notificationTags') }}</legend>
                        <input v-model="playout.notification.tags" type="text" class="input input-sm w-full max-w-lg" />
                    </fieldset>
                </div>
            </template>

            <div class="text-xl pt-3 md:text-right">{{ t('config.task') }}:</div>
            <div class="md:pt-4">
                <p class="mb-2 whitespace-pre-line">{{ t('config.taskHelp') }}</p>

                <fieldset class="fieldset mt-2 rounded-box w-full">
                    <label class="fieldset-label text-base-content">
                        <input v-model="playout.task.enable" type="checkbox" class="checkbox" />
                        {{ t('config.enable') }}
                    </label>
                </fieldset>

                <fieldset v-if="playout.task.enable" class="fieldset" :disabled="!isGlobalAdmin">
                    <legend class="fieldset-legend">{{ t('config.taskPathLabel') }}</legend>
                    <div class="join w-full max-w-lg">
                        <input
                            v-model="playout.task.path"
                            type="text"
                            name="task_path"
                            class="input input-sm join-item w-full min-w-0"
                        />
                        <button
                            type="button"
                            class="btn btn-sm join-item"
                            :title="t('fileBrowser.title')"
                            :aria-label="t('fileBrowser.title')"
                            @click="pathField = 'task'"
                        >
                            <i class="bi-folder2-open" aria-hidden="true" />
                        </button>
                    </div>
                    <p class="fieldset-label items-baseline">{{ t('config.taskPath') }}</p>
                    <FieldNote v-if="!isGlobalAdmin">{{ t('config.serverPathsGlobalAdmin') }}</FieldNote>
                </fieldset>
            </div>

            <div class="md:col-span-2">
                <UnsavedBar
                    :dirty="form.dirty.value"
                    :saving="form.saving.value"
                    :error="form.error.value"
                    :restart-hint="restartHint"
                    @save="form.save"
                    @discard="form.discard"
                />
            </div>
        </form>
    </div>

    <FileBrowserModal
        :show="Boolean(pathField)"
        :initial-path="browserPath"
        :mode="browserMode"
        :path-format="pathField === 'task' ? 'absolute' : 'relative'"
        :extensions="browserExtensions"
        :load="loadPaths"
        @select="selectPath"
        @close="pathField = undefined"
    />

    <GenericModal
        :title="t('config.restartTile')"
        :text="t(configStore.restartInterrupts ? 'config.restartText' : 'config.reloadText')"
        :show="configStore.showRestartModal"
        :modal-action="configStore.restart"
    />
</template>
