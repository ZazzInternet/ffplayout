<script setup lang="ts">
import dayjs from 'dayjs'
import customParseFormat from 'dayjs/plugin/customParseFormat.js'
import LocalizedFormat from 'dayjs/plugin/localizedFormat.js'
import timezone from 'dayjs/plugin/timezone.js'
import utc from 'dayjs/plugin/utc.js'

import { computed, ref, onMounted, onBeforeUnmount, watch, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { throttle } from 'es-toolkit/function'
import { storeToRefs } from 'pinia'
import { useEventSource, useElementSize } from '@vueuse/core'

import { authFetch } from '@/composables/authFetch'
import { resolvePreviewUrl } from '@/composables/previewUrl'
import { stringFormatter } from '@/composables/helper'
import { INGEST_EXTENSIONS } from '@/composables/ingest'
import { useLivePlaylistSchedule } from '@/composables/useLivePlaylistSchedule'
import { playoutDisplay } from '@/composables/livePlaylistSchedule'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'
import { useIngest } from '@/stores/ingest'
import { useLibrary } from '@/stores/library'
import { usePlaylist } from '@/stores/playlist'

import 'dayjs/locale/de'
import 'dayjs/locale/en'
import 'dayjs/locale/es'
import 'dayjs/locale/pt-br'
import 'dayjs/locale/ru'

dayjs.extend(customParseFormat)
dayjs.extend(LocalizedFormat)
dayjs.extend(timezone)
dayjs.extend(utc)

import VideoPlayer from '@/components/utils/VideoPlayer.vue'
import MoqPlayer from '@/components/utils/MoqPlayer.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import ChannelZone from '@/components/channel/ChannelZone.vue'

const pageLocation = window.location
const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const playlistStore = usePlaylist()
const ingestStore = useIngest()
const { filename, secToHMS } = stringFormatter()
const { i } = storeToRefs(useConfig())

const currentDefault = {
    uid: '',
    title: t('control.noClip'),
    source: t('control.noClip'),
    duration: 0,
    in: 0,
    out: 0,
    ad: false,
} as PlaylistItem

playlistStore.current = currentDefault

const timeStr = ref('00:00:00')
const timer = ref()
const errorCounter = ref(0)
const controlsUnlocked = ref(false)
const lastReportedRunning = ref<boolean | null>(null)
const moqAudioLevel = ref<AudioLevel | null>(null)
const volumeLevel = ref(configStore.playout.audio?.volume ?? 1)
const liveRequestPending = ref(false)
const ingestStatusReceived = ref(false)
const liveInputs = computed(() => {
    const inputs: LiveInputStatus[] = ingestStatusReceived.value
        ? playlistStore.ingestInputs
        : (configStore.playoutSaved.ingest?.listeners ?? [])
              .filter((input) => input.enabled)
              .map((input) => ({ ...input, session: '', ready: false, selected: false }))

    return inputs
        .filter((input) => !input.auto_takeover)
        .map((input) => ({ ...input, name: input.name ?? '', backend: input.backend ?? '', status: input }))
})
// More time for the transmission on air: the playlist slot that shows a live
// input, or a live input on air whose link has an end time.
const extending = ref(false)
const extendTarget = computed(() => {
    const id =
        playlistStore.ingestSlot?.listener_id ?? (playlistStore.ingestRuns ? playlistStore.ingestListenerId : null)
    const input = playlistStore.ingestInputs.find((item) => item.id === id)

    if (id === null || id === undefined) return undefined

    // The playlist names a live input that was deleted: nothing to wait for or extend.
    if (!ingestStore.inputs.some((item) => item.id === id)) return { id, missing: true, waiting: false }
    if (!playlistStore.ingestSlot && !input?.valid_until) return undefined

    return { id, missing: false, waiting: Boolean(playlistStore.ingestSlot) && !playlistStore.ingestRuns }
})

async function extendLive(minutes: number) {
    const target = extendTarget.value
    if (!target || !controlsUnlocked.value || extending.value) return

    extending.value = true
    try {
        await ingestStore.extend(target.id, minutes)
        indexStore.msgAlert('success', t('ingest.extended', { minutes }), 2)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 4)
    } finally {
        extending.value = false
    }
}

const liveSwitching = computed(() =>
    playlistStore.ingestInputs.some(
        (input) => input.selected !== (playlistStore.ingestRuns && playlistStore.ingestListenerId === input.id),
    ),
)

function liveButtonLabel(input: (typeof liveInputs.value)[number]) {
    const name = input.name.trim() || `${input.backend.toUpperCase()} #${input.id}`
    const active = playlistStore.ingestRuns && playlistStore.ingestListenerId === input.id
    const key =
        input.status?.selected !== active && (input.status?.selected || active)
            ? 'control.liveSwitching'
            : active
              ? 'control.liveEnd'
              : input.status?.ready
                ? 'control.liveTake'
                : 'control.liveNoSignal'

    return `${name} · ${t(key)}`
}

async function selectLiveInput(input: (typeof liveInputs.value)[number]) {
    const session = input.status?.session
    if (!session || !controlsUnlocked.value || liveRequestPending.value || liveSwitching.value) return

    liveRequestPending.value = true
    const channelId = configStore.channels[configStore.i]?.id
    try {
        await authFetch(`/api/control/${channelId}/ingest`, {
            method: 'PUT',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ listener_id: input.id, session, active: !input.status?.selected }),
        })
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 3)
    } finally {
        liveRequestPending.value = false
    }
}
const useMoqPreview = computed(() =>
    [configStore.playoutSaved.output, ...(configStore.playoutSaved.outputs ?? [])].some(
        (output) => output?.enabled && output.mode === 'moq',
    ),
)
const timeDiv = useTemplateRef('timeDiv')
const { width } = useElementSize(timeDiv)

const streamUrl = ref(`/data/event/${configStore.channels[configStore.i]?.id}?endpoint=playout&uuid=${authStore.uuid}`)

const activeIngestLabel = computed(() => {
    const id = playlistStore.ingestListenerId

    if (id === null) return t('control.ingest')

    const backend = playlistStore.ingestListenerBackend?.toUpperCase()
    const name = playlistStore.ingestListenerName?.trim()
    const details = name && backend ? `${name} (${backend} #${id})` : backend ? `${backend} #${id}` : `#${id}`

    return `${t('control.ingest')}: ${details}`
})

const liveSourceName = computed(() => {
    const id = playlistStore.ingestListenerId
    const name = playlistStore.ingestListenerName?.trim()

    if (name) return name

    return id === null ? t('ingest.one') : `${playlistStore.ingestListenerBackend?.toUpperCase() ?? ''} #${id}`.trim()
})
// On air for its own playlist entry, or in place of the playlist.
const liveFromPlaylist = computed(
    () => playlistStore.ingestSlot !== null && playlistStore.ingestSlot.listener_id === playlistStore.ingestListenerId,
)

type ProcessCommand = 'start' | 'stop' | 'pause' | 'resume' | 'reload'

const processPending = ref(false)
const showStopModal = ref(false)

// What the channel sends right now, in the words an operator uses.
const channelState = computed(() => {
    if (!playlistStore.playoutIsRunning) return 'off'
    if (playlistStore.ingestRuns) return 'live'

    return playlistStore.paused ? 'paused' : 'on'
})

const stateBadge = computed(
    () =>
        ({
            off: { class: 'badge-neutral', dot: 'bg-base-content/40', label: 'control.stateOff' },
            live: { class: 'badge-error text-white', dot: 'bg-white animate-pulse', label: 'control.stateLive' },
            paused: { class: 'badge-warning', dot: 'bg-black/70', label: 'control.statePaused' },
            on: { class: 'badge-success text-black', dot: 'bg-black/70 animate-pulse', label: 'control.stateOn' },
        })[channelState.value],
)

// One button starts, pauses and resumes: it always offers the next sensible step.
const mainAction = computed(() => {
    if (channelState.value === 'off') {
        return { command: 'start' as const, icon: 'bi-play-fill', label: 'control.startShort', class: 'btn-success' }
    }

    if (playlistStore.paused) {
        return { command: 'resume' as const, icon: 'bi-play-fill', label: 'control.resume', class: 'btn-success' }
    }

    return { command: 'pause' as const, icon: 'bi-pause-fill', label: 'control.pause', class: 'btn-warning' }
})

const mainDisabled = computed(
    () =>
        !controlsUnlocked.value ||
        processPending.value ||
        (mainAction.value.command === 'pause' && playlistStore.ingestRuns),
)
const mainTitle = computed(() => {
    if (!controlsUnlocked.value) return t('control.controlsLocked')
    if (mainAction.value.command === 'pause') {
        return t(playlistStore.ingestRuns ? 'control.pauseDisabledLive' : 'control.pauseHelp')
    }

    return t(mainAction.value.command === 'resume' ? 'control.resumeHelp' : 'control.start')
})

// The filler of a paused channel and a live input are not part of the playlist.
const navigationDisabled = computed(
    () =>
        !controlsUnlocked.value || !playlistStore.playoutIsRunning || playlistStore.ingestRuns || playlistStore.paused,
)
const navigationTitle = (label: string) => {
    if (!controlsUnlocked.value) return t('control.controlsLocked')
    if (playlistStore.ingestRuns) return t('control.navigationDisabledLive')
    if (playlistStore.paused) return t('control.navigationDisabledPaused')

    if (label === 'control.next' && onLastClip.value) return t('control.lastClipHint')

    return t(label)
}

/** On the last clip of a playlist "next" has nowhere to go; the clip just plays on. */
const onLastClip = computed(
    () =>
        !configStore.usesCalendar &&
        playlistStore.playlist.length > 0 &&
        playlistStore.currentIndex >= playlistStore.playlist.length - 1,
)

const library = useLibrary()

/**
 * "Sincronizar" returns a calendar entry to the clip its time asks for. A
 * playlist bound to the day is reset to its schedule. The default playlist
 * and the filler follow no clock, so there is nothing to return to.
 */
const syncAvailable = computed(() => !configStore.usesCalendar || playlistStore.onAir?.source === 'schedule')
const syncTitle = computed(() => {
    if (navigationDisabled.value) return navigationTitle('control.reset')
    if (!syncAvailable.value) return t('control.syncOnlySchedule')

    return t(configStore.usesCalendar ? 'control.syncSchedule' : 'control.reset')
})

/** Length of the playlist on air; the editor may show another one. */
const onAirTotal = computed(() => {
    if (configStore.usesCalendar) return library.byId(playlistStore.onAir?.playlist_id)?.length

    return playlistStore.playlist.reduce((total, { in: seek, out }) => total + (out - seek), 0)
})

const navigationButtons = [
    { command: 'back', icon: 'bi-skip-start-fill', label: 'control.last', short: 'control.lastShort' },
    { command: 'next', icon: 'bi-skip-end-fill', label: 'control.next', short: 'control.nextShort' },
]

// 'http://127.0.0.1:8787/data/event/1?endpoint=playout&uuid=f2f8c29b-712a-48c5-8919-b535d3a05a3a'
const { status, data, error, close } = useEventSource(streamUrl, [], {
    autoReconnect: {
        retries: -1,
        delay: 1000,
        onFailed() {
            indexStore.sseConnected = false
        },
    },
})

onMounted(() => {
    clock()
})

onBeforeUnmount(() => {
    indexStore.sseConnected = false
    close()
    playlistStore.liveScheduledClip = undefined

    if (timer.value) {
        clearTimeout(timer.value)
    }
})

watch([status, error], async () => {
    if (status.value === 'OPEN') {
        indexStore.sseConnected = true
        errorCounter.value = 0
    } else {
        indexStore.sseConnected = false
        errorCounter.value += 1

        if (errorCounter.value > 11) {
            await authStore.obtainUuid()
            streamUrl.value = `/data/event/${configStore.channels[configStore.i]?.id}?endpoint=playout&uuid=${
                authStore.uuid
            }`
            errorCounter.value = 0
        }
    }
})

watch([data], () => {
    if (data.value && data.value !== 'connected') {
        try {
            const playout_status = JSON.parse(data.value) as PlayoutStatus
            if (playout_status.running === false) {
                playlistStore.playoutIsRunning = false
                resetStatus()
                playlistStore.ingestInputs = playout_status.ingest_inputs ?? []
                updateControlsForStatus(false)
            } else {
                playlistStore.setStatus(playout_status)
                updateControlsForStatus(true)
            }
            ingestStatusReceived.value = true
        } catch {
            indexStore.sseConnected = true
            playlistStore.playoutIsRunning = false
            resetStatus()
            updateControlsForStatus(false)
        }
    }
})

watch([i], () => {
    controlsUnlocked.value = false
    lastReportedRunning.value = null
    resetStatus()
    volumeLevel.value = configStore.playout.audio?.volume ?? 1

    streamUrl.value = `/data/event/${configStore.channels[configStore.i]?.id}?endpoint=playout&uuid=${authStore.uuid}`

    if (timer.value) {
        clearTimeout(timer.value)
    }
})

const scheduled = useLivePlaylistSchedule(() => ({
    // Only a playlist bound to the day says which clip a live input replaces;
    // a prepared playlist plays one clip after the other at any time.
    active:
        playlistStore.ingestRuns &&
        playlistStore.playoutIsRunning &&
        configStore.playoutSaved.processing.mode === 'playlist' &&
        !configStore.usesCalendar,
    channel: configStore.channels[configStore.i]?.id,
    timezone: configStore.channelTimezone,
    start: configStore.playoutSaved.playlist.startInSec,
    length: configStore.playoutSaved.playlist.lengthInSec,
    infinite: configStore.playoutSaved.playlist.infinit,
    shift: playlistStore.shift,
}))
watch(
    scheduled,
    (position) => {
        playlistStore.liveScheduledClip = position
    },
    { immediate: true, flush: 'sync' },
)

const display = computed(() =>
    playoutDisplay(
        configStore.playoutSaved.processing.mode,
        playlistStore.ingestRuns,
        playlistStore.current,
        playlistStore.elapsedSec,
        playlistStore.progressValue,
        scheduled.value,
    ),
)

function audioMeterValue() {
    const peak = (useMoqPreview.value ? moqAudioLevel.value : playlistStore.audioLevel)?.peak_db ?? -100

    return Math.min(100, Math.max(0, ((peak + 60) / 60) * 100))
}

function volumeIcon() {
    if (volumeLevel.value <= 0) {
        return 'bi-volume-mute'
    }

    if (volumeLevel.value < 1.01) {
        return 'bi-volume-down'
    }

    if (volumeLevel.value < 2) {
        return 'bi-volume-up'
    }

    return 'bi-volume-up'
}

const applyVolumeControl = throttle(async () => {
    if (!controlsUnlocked.value) return

    const volume = Math.min(1.5, Math.max(0, Number(volumeLevel.value) || 0))
    volumeLevel.value = volume
    configStore.playout.audio.volume = volume

    try {
        await configStore.applyAudioEffects(volume)
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 3)
    }
}, 250)

function muteAudio() {
    if (!controlsUnlocked.value) return

    if (configStore.playout.audio.volume === 0) {
        volumeLevel.value = 1
    } else {
        volumeLevel.value = 0
    }

    configStore.playout.audio.volume = volumeLevel.value
    configStore.applyAudioEffects(volumeLevel.value)
}

async function clock() {
    async function setTime(resolve: any) {
        timeStr.value = dayjs().tz(configStore.channelTimezone).format('HH:mm:ss')
        timer.value = setTimeout(() => setTime(resolve), 1000)
    }
    return new Promise((resolve) => setTime(resolve))
}

function resetStatus() {
    ingestStatusReceived.value = false
    playlistStore.ingestInputs = []
    playlistStore.ingestSlot = null
    playlistStore.ingestRuns = false
    playlistStore.paused = false
    playlistStore.onAir = null
    playlistStore.ingestListenerId = null
    playlistStore.ingestListenerName = null
    playlistStore.ingestListenerBackend = null
    playlistStore.elapsedSec = 0
    playlistStore.shift = 0
    playlistStore.audioLevel = null
    moqAudioLevel.value = null
    playlistStore.current = currentDefault
}

function updateControlsForStatus(running: boolean) {
    if (lastReportedRunning.value !== running) {
        controlsUnlocked.value = !running
    }

    lastReportedRunning.value = running
}

/**
 * Start, pause, resume, reload or switch off the channel. Only switching off
 * and a reload the server cannot do otherwise close the outputs.
 */
async function sendProcess(command: ProcessCommand) {
    if (!controlsUnlocked.value || processPending.value) return

    processPending.value = true
    const id = configStore.channels[configStore.i]?.id

    try {
        await authFetch(`/api/control/${id}/process`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ command }),
        })

        if (command === 'start') {
            playlistStore.scrollToItem = true
        } else if (command === 'pause' || command === 'resume') {
            // Show the new state at once; the next status event confirms it.
            playlistStore.paused = command === 'pause'
        }
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? e?.message ?? String(e), 3)
    } finally {
        processPending.value = false
    }
}

function confirmStop(stop: boolean) {
    showStopModal.value = false

    if (stop) sendProcess('stop')
}

const controlPlayout = throttle(async (state: string) => {
    if (!controlsUnlocked.value) return

    /*
        Control playout:
        - jump to next clip
        - jump to last clip
        - reset playout state
    */
    if (playlistStore.ingestRuns || playlistStore.paused) return
    const id = configStore.channels[configStore.i]?.id

    await authFetch<{ operation?: string; reason?: string }>(`/api/control/${id}/playout`, {
        method: 'POST',
        headers: { ...configStore.contentType, ...authStore.authHeader },
        body: JSON.stringify({ control: state }),
    })
        .then((result) => {
            if (result.reason === 'live_ingest_active') {
                indexStore.msgAlert('warning', t('control.navigationDisabledLive'), 3)
            } else if (result.reason === 'first_clip') {
                indexStore.msgAlert('warning', t('control.firstClip'), 3)
            } else if (state === 'next' && !result.operation) {
                indexStore.msgAlert('warning', t('control.lastClipHint'), 3)
            }
        })
        .catch((e) => {
            indexStore.msgAlert('error', e.data, 3)
        })
}, 1000)
</script>
<template>
    <div class="w-full">
        <div
            class="grid grid-cols-[80px_auto] md:grid-cols-[auto_80px_360px] lg:grid-cols-[auto_80px_510px] xl:grid-cols-[512px_auto_80px_450px]"
        >
            <div class="order-1 col-span-2 md:col-span-1 p-1">
                <div
                    class="relative bg-base-100 w-full h-full rounded-sm shadow-sm flex items-center p-2 transition-shadow"
                    :class="
                        playlistStore.ingestRuns
                            ? 'ring-2 ring-error'
                            : playlistStore.paused
                              ? 'ring-2 ring-warning'
                              : ''
                    "
                >
                    <div
                        v-if="playlistStore.ingestRuns"
                        class="pointer-events-none absolute left-4 top-4 z-10 flex max-w-[calc(100%-2rem)] flex-col items-start gap-1"
                        role="status"
                    >
                        <span class="badge badge-error gap-1.5 font-bold text-white shadow">
                            <span class="size-2 shrink-0 animate-pulse rounded-full bg-white" aria-hidden="true" />
                            {{ t('ingest.onAirBadge') }}
                        </span>
                        <span class="max-w-full truncate rounded bg-black/70 px-2 py-0.5 text-xs text-white">
                            {{ liveSourceName }} ·
                            {{ t(liveFromPlaylist ? 'ingest.inPlaylistSlot' : 'ingest.overridingPlaylist') }}
                        </span>
                    </div>
                    <div
                        v-else-if="playlistStore.paused"
                        class="pointer-events-none absolute left-4 top-4 z-10 flex max-w-[calc(100%-2rem)] flex-col items-start gap-1"
                        role="status"
                    >
                        <span class="badge badge-warning gap-1.5 font-bold shadow">
                            <i class="bi-pause-fill" aria-hidden="true" />
                            {{ t('control.statePaused') }}
                        </span>
                        <span class="max-w-full truncate rounded bg-black/70 px-2 py-0.5 text-xs text-white">
                            {{ t('control.pausedHint') }}
                        </span>
                    </div>
                    <div class="w-full aspect-video">
                        <MoqPlayer
                            v-if="useMoqPreview"
                            audio-meter
                            @audio-level="moqAudioLevel = $event"
                            :key="configStore.channels[configStore.i]?.id"
                            :channel="configStore.channels[configStore.i]?.id"
                        />
                        <VideoPlayer
                            v-else-if="configStore.showPlayer && configStore.channels[configStore.i]"
                            :key="configStore.i"
                            class="live-player"
                            live
                            :src="
                                resolvePreviewUrl(configStore.channels[configStore.i]?.preview_url ?? '', pageLocation)
                            "
                            type="application/x-mpegURL"
                        />
                    </div>
                </div>
            </div>

            <div
                class="order-2 md:order-4 xl:order-2 col-span-2 md:col-span-3 xl:col-span-1 bg-base-200 h-full grid grid-cols-1 xs:grid-cols-2"
            >
                <div class="col-span-1 p-1">
                    <div
                        ref="timeDiv"
                        class="relative w-full h-full bg-base-100 rounded-sm p-6 flex justify-center items-center shadow"
                    >
                        <span
                            class="font-['DigitalNumbers'] tracking-tighter"
                            :style="{ 'font-size': `${width / 6}px` }"
                            :aria-label="t('zone.channelClock')"
                        >
                            {{ timeStr }}
                        </span>
                        <!-- The clock shows the channel time, which the calendar follows. -->
                        <ChannelZone
                            :zone="configStore.channelTimezone"
                            class="absolute inset-x-2 bottom-1 justify-center text-[11px] text-base-content/70"
                        />
                    </div>
                </div>

                <div class="col-span-1 p-1 min-h-[50%]">
                    <div
                        class="w-full h-full bg-base-100 rounded-sm font-['DigitalNumbers'] p-6 text-3xl md:text-2xl 2xl:text-5xl 3xl:text-7xl tracking-tighter flex justify-center items-center shadow"
                        :style="{ 'font-size': `${width / 6}px` }"
                    >
                        {{ display.remaining == null ? '—' : secToHMS(display.remaining) }}
                    </div>
                </div>

                <div class="col-span-1 xs:col-span-2 p-1">
                    <div class="w-full h-full bg-base-100 rounded-sm flex items-center px-3 py-2 xl:py-1 shadow">
                        <div class="w-full h-full flex flex-col content-center">
                            <div
                                v-if="playlistStore.ingestRuns"
                                class="flex flex-1 items-center gap-2 font-bold content-center leading-5 min-w-0"
                                :title="activeIngestLabel"
                            >
                                <span
                                    class="size-2.5 shrink-0 animate-pulse rounded-full bg-error"
                                    aria-hidden="true"
                                />
                                <span class="truncate">{{ activeIngestLabel }}</span>
                            </div>
                            <div
                                v-else-if="playlistStore.paused"
                                class="flex flex-1 items-center gap-2 font-bold content-center leading-5 min-w-0"
                                :title="t('control.pausedHint')"
                            >
                                <i class="bi-pause-circle-fill shrink-0 text-warning" aria-hidden="true" />
                                <span class="truncate">
                                    {{ t('control.statePaused') }} · {{ t('control.pausedHint') }}
                                </span>
                            </div>
                            <div
                                v-else
                                class="flex-1 font-bold text truncate content-center leading-5"
                                :class="{
                                    'text-base-content/60': playlistStore.current.ad,
                                }"
                                :title="playlistStore.current.title || filename(playlistStore.current.source)"
                            >
                                {{
                                    playlistStore.current.title ||
                                    filename(playlistStore.current.source) ||
                                    t('control.noClip')
                                }}
                            </div>
                            <div class="flex-1 content-center leading-5 text-sm md:text-base">
                                <strong> {{ t('player.duration') }}: </strong>
                                {{ display.clip ? secToHMS(display.clip.duration) : '—' }} |
                                <strong> {{ t('player.in') }}: </strong>
                                {{ display.clip ? secToHMS(display.clip.in) : '—' }} |
                                <strong> {{ t('player.out') }}: </strong>
                                {{ display.clip ? secToHMS(display.clip.out) : '—' }}

                                <template v-if="playlistStore.shift !== 0">
                                    | <strong>{{ t('player.shift') }}:</strong>
                                    {{ secToHMS(playlistStore.shift) }}
                                </template>
                            </div>
                            <div class="flex-1 content-center leading-5 text-sm md:text-base">
                                <strong> {{ t('player.total') }}: </strong>
                                {{ onAirTotal === undefined ? '—' : secToHMS(onAirTotal) }}
                            </div>
                            <div class="flex-1 content-center">
                                <progress
                                    class="progress progress-accent w-full"
                                    :value="display.progress && display.progress <= 100 ? display.progress : 0"
                                    max="100"
                                />
                            </div>
                        </div>
                    </div>
                </div>
            </div>

            <div class="order-3 md:order-2 xl:order-3 p-1">
                <div class="bg-base-100 h-full min-h-24 rounded-sm shadow flex flex-col items-center p-2 gap-2">
                    <div class="flex flex-1 min-h-20 items-stretch justify-center gap-3 w-full">
                        <div
                            class="relative min-h-20 w-3.5 shrink-0 border border-base-content/30 rounded-full overflow-hidden"
                        >
                            <div
                                class="h-full w-full bg-linear-to-t from-success from-70% via-warning via-80% to-error to-100%"
                            >
                                <div
                                    class="absolute top-0 left-0 w-full bg-base-300"
                                    :class="useMoqPreview ? '' : 'transition-[height] duration-200'"
                                    :style="{ height: `${100 - audioMeterValue()}%` }"
                                />
                            </div>
                        </div>
                        <input
                            v-model.number="volumeLevel"
                            type="range"
                            min="0"
                            max="1.5"
                            step="0.01"
                            :aria-label="t('control.volume')"
                            aria-orientation="vertical"
                            class="range range-vertical range-primary disabled:opacity-100 border border-base-content/30 bg-base-300 self-stretch min-h-20 shrink-0"
                            style="height: auto; --range-thumb-size: 0.875rem; --range-p: 0.125rem"
                            :disabled="!controlsUnlocked"
                            @input="applyVolumeControl"
                        />
                    </div>
                    <div class="flex items-center justify-center">
                        <button
                            type="button"
                            class="btn btn-ghost btn-xs shrink-0 flex items-center justify-center px-0.5 text-base"
                            :disabled="!controlsUnlocked"
                            :aria-label="t('control.mute')"
                            @click="muteAudio"
                        >
                            <i class="block text-[1.25rem] leading-none before:align-baseline" :class="volumeIcon()" />
                        </button>
                        <span class="w-7 text-center text-xs tabular-nums">{{ volumeLevel.toFixed(2) }}</span>
                    </div>
                </div>
            </div>

            <div class="order-3 xl:order-4 p-1">
                <div class="bg-base-100 h-full flex flex-col rounded-sm shadow">
                    <div class="flex items-center gap-2 px-2 pt-2">
                        <span class="badge gap-1.5 font-bold" :class="stateBadge.class" role="status">
                            <span class="size-2 shrink-0 rounded-full" :class="stateBadge.dot" aria-hidden="true" />
                            {{ t(stateBadge.label) }}
                        </span>
                        <span class="flex-1" />
                        <button
                            type="button"
                            class="btn btn-xs shrink-0 gap-1"
                            :class="controlsUnlocked ? 'btn-ghost text-warning' : 'btn-outline'"
                            :title="t(controlsUnlocked ? 'control.lockControls' : 'control.unlockControls')"
                            :aria-pressed="controlsUnlocked"
                            @click="controlsUnlocked = !controlsUnlocked"
                        >
                            <i :class="controlsUnlocked ? 'bi-unlock-fill' : 'bi-lock-fill'" aria-hidden="true" />
                            {{ t(controlsUnlocked ? 'control.lockShort' : 'control.unlockShort') }}
                        </button>
                    </div>
                    <div class="grid min-h-0 w-full flex-1 grid-cols-[1fr_1.5fr_1fr] gap-2 p-2">
                        <div :title="navigationTitle(navigationButtons[0]!.label)">
                            <button
                                type="button"
                                class="btn h-full min-h-16 w-full flex-col gap-0.5 px-1"
                                :aria-label="t(navigationButtons[0]!.label)"
                                :disabled="navigationDisabled"
                                @click="controlPlayout('back')"
                            >
                                <i
                                    class="text-3xl leading-none"
                                    :class="navigationButtons[0]!.icon"
                                    aria-hidden="true"
                                />
                                <span class="text-xs font-normal">{{ t(navigationButtons[0]!.short) }}</span>
                            </button>
                        </div>
                        <div :title="mainTitle">
                            <button
                                type="button"
                                class="btn h-full min-h-16 w-full flex-col gap-0.5 px-1"
                                :class="[mainAction.class, channelState === 'paused' && 'animate-pulse']"
                                :disabled="mainDisabled"
                                @click="sendProcess(mainAction.command)"
                            >
                                <span v-if="processPending" class="loading loading-spinner" aria-hidden="true" />
                                <i v-else class="text-5xl leading-none" :class="mainAction.icon" aria-hidden="true" />
                                <span class="text-sm font-bold">{{ t(mainAction.label) }}</span>
                            </button>
                        </div>
                        <div :title="navigationTitle(navigationButtons[1]!.label)">
                            <button
                                type="button"
                                class="btn h-full min-h-16 w-full flex-col gap-0.5 px-1"
                                :aria-label="t(navigationButtons[1]!.label)"
                                :disabled="navigationDisabled"
                                @click="controlPlayout('next')"
                            >
                                <i
                                    class="text-3xl leading-none"
                                    :class="navigationButtons[1]!.icon"
                                    aria-hidden="true"
                                />
                                <span class="text-xs font-normal">{{ t(navigationButtons[1]!.short) }}</span>
                            </button>
                        </div>
                    </div>
                    <div class="grid w-full grid-cols-3 gap-2 px-2 pb-2">
                        <div :title="syncTitle">
                            <button
                                type="button"
                                class="btn btn-sm w-full gap-1 px-1"
                                :disabled="navigationDisabled || !syncAvailable"
                                @click="controlPlayout('reset')"
                            >
                                <i class="bi-arrow-repeat" aria-hidden="true" />
                                <span class="truncate">{{ t('control.resetShort') }}</span>
                            </button>
                        </div>
                        <div :title="controlsUnlocked ? t('control.reloadHelp') : t('control.controlsLocked')">
                            <button
                                type="button"
                                class="btn btn-sm w-full gap-1 px-1"
                                :disabled="!controlsUnlocked || processPending || !playlistStore.playoutIsRunning"
                                @click="sendProcess('reload')"
                            >
                                <i class="bi-arrow-clockwise" aria-hidden="true" />
                                <span class="truncate">{{ t('control.reload') }}</span>
                            </button>
                        </div>
                        <div :title="controlsUnlocked ? t('control.stop') : t('control.controlsLocked')">
                            <button
                                type="button"
                                class="btn btn-sm btn-outline btn-error w-full gap-1 px-1"
                                :disabled="!controlsUnlocked || processPending || !playlistStore.playoutIsRunning"
                                @click="showStopModal = true"
                            >
                                <i class="bi-power" aria-hidden="true" />
                                <span class="truncate">{{ t('control.stopShort') }}</span>
                            </button>
                        </div>
                    </div>
                    <div
                        v-if="extendTarget || liveInputs.length"
                        class="w-full px-2 pb-2"
                        :title="!controlsUnlocked ? t('control.controlsLocked') : undefined"
                    >
                        <div class="flex items-center gap-2">
                            <div
                                v-if="extendTarget"
                                class="flex shrink-0 items-center gap-1"
                                role="group"
                                :aria-label="t('ingest.extend')"
                            >
                                <span
                                    v-if="extendTarget.missing"
                                    class="badge badge-sm badge-error"
                                    :title="t('ingest.missing')"
                                >
                                    <i class="bi-exclamation-triangle-fill" aria-hidden="true" />
                                    {{ t('ingest.notFound') }}
                                </span>
                                <span
                                    v-else-if="extendTarget.waiting"
                                    class="badge badge-sm badge-warning"
                                    :title="t('ingest.waitingHelp')"
                                >
                                    {{ t('ingest.waiting') }}
                                </span>
                                <span v-if="!extendTarget.missing" class="text-xs text-base-content/70">
                                    {{ t('ingest.extend') }}
                                </span>
                                <template v-if="!extendTarget.missing">
                                    <button
                                        v-for="minutes in INGEST_EXTENSIONS"
                                        :key="minutes"
                                        type="button"
                                        class="btn btn-xs btn-outline"
                                        :disabled="!controlsUnlocked || extending"
                                        :title="t('ingest.extendHelp', { minutes })"
                                        @click="extendLive(minutes)"
                                    >
                                        +{{ minutes }}
                                    </button>
                                </template>
                            </div>
                            <div v-if="liveInputs.length" class="flex flex-wrap gap-2 min-w-0">
                                <button
                                    v-for="input in liveInputs"
                                    :key="input.id"
                                    type="button"
                                    class="btn btn-xs h-auto min-h-7 py-1"
                                    :class="input.status?.selected ? 'btn-success text-black' : 'btn-outline'"
                                    :disabled="
                                        !controlsUnlocked ||
                                        !playlistStore.playoutIsRunning ||
                                        liveRequestPending ||
                                        liveSwitching ||
                                        (!input.status?.ready && !input.status?.selected)
                                    "
                                    :aria-pressed="!!input.status?.selected"
                                    @click="selectLiveInput(input)"
                                >
                                    <span
                                        v-if="!input.status?.selected"
                                        class="size-1.5 shrink-0 rounded-full"
                                        :class="input.status?.ready ? 'bg-success' : 'bg-error'"
                                        aria-hidden="true"
                                    />
                                    {{ liveButtonLabel(input) }}
                                </button>
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <GenericModal
            :show="showStopModal"
            :title="t('control.stopConfirmTitle')"
            :text="t('control.stopConfirmText')"
            :modal-action="confirmStop"
        />
    </div>
</template>
