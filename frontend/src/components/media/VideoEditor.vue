<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { createFilePreviewUrl } from '@/composables/fileAccess'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useVideoProjects, type VideoProjectDraft } from '@/stores/videoProjects'

const props = defineProps<{
    channel: number
    /** The project to change; none starts a new video. */
    project?: VideoProject
}>()

const emit = defineEmits<{ close: [] }>()

/** How the video sounds. */
type Sound = 'narration' | 'upload' | 'music' | 'silent'
/** A picture of the video: stored on the server, or still to be sent. */
type Picture = { key: string; url: string; path?: string; file?: File }
type Stage = 'pictures' | 'script' | 'clips' | 'voice' | 'render'

const LENGTHS = [15, 30, 60]
const MIN_SECONDS = 5
const MAX_SECONDS = 600
const MAX_PICTURES = 20
const PICTURE_TYPES = '.jpg,.jpeg,.png,.webp'
const AUDIO_TYPES = '.mp3,.wav,.m4a,.aac,.ogg,.flac'
const POLL_MS = 1000

const { t } = useI18n()
const authStore = useAuth()
const indexStore = useIndex()
const videos = useVideoProjects()

const step = ref<'brief' | 'working' | 'review'>('brief')
const projectId = ref(0)
const name = ref('')
const seconds = ref(30)
const briefing = ref('')
const pictures = ref<Picture[]>([])
/** Where the pictures come from: the author, or made from the text alone. */
const source = ref<'pictures' | 'text' | 'ai'>('pictures')
const sound = ref<Sound>('silent')
const voice = ref('')
const voiceFile = ref<File>()
const music = ref('')
const musicFile = ref<File>()
const musicVolume = ref(0.5)
const dragging = ref(false)

const stage = ref<Stage>('pictures')
const progress = ref(0)
const failure = ref('')

// What the review step shows and edits.
const result = ref<VideoProject>()
const scenes = ref<VideoScene[]>([])
const narration = ref('')
const wish = ref('')
const videoUrl = ref('')
const thumbnails = reactive(new Map<string, string>())
const detailsOpen = ref(false)

let pollTimer: ReturnType<typeof setTimeout> | undefined
let alive = true

const options = computed(() => videos.options)
const customLength = computed(() => !LENGTHS.includes(seconds.value))
const stages = computed<Stage[]>(() => {
    if (source.value === 'ai') {
        const list: Stage[] = ['clips']

        if (sound.value === 'narration' && options.value.voice && options.value.script) list.push('voice')

        list.push('render')

        return list
    }

    const list: Stage[] = ['pictures']

    if (options.value.script || source.value === 'text') list.push('script')
    if (sound.value === 'narration' && options.value.voice) list.push('voice')

    list.push('render')

    return list
})
/** Why the video cannot be made yet; empty when it can. */
const problem = computed(() => {
    if (!name.value.trim()) return t('video.needName')
    if (source.value === 'pictures' && pictures.value.length === 0) return t('video.needPictures')
    if (!(seconds.value >= MIN_SECONDS && seconds.value <= MAX_SECONDS)) {
        return t('video.needLength', { min: MIN_SECONDS, max: MAX_SECONDS })
    }
    if (source.value === 'ai' && !options.value.video) return t('video.noVideoService')
    if ((options.value.script || source.value !== 'pictures') && !briefing.value.trim()) {
        return t('video.needBriefing')
    }
    if (sound.value === 'narration' && !voice.value) return t('video.needVoice')
    if (sound.value === 'upload' && !voiceFile.value && !hasUploadedVoice.value) return t('video.needAudioFile')
    if (sound.value === 'music' && !music.value && !musicFile.value) return t('video.needMusic')

    return ''
})
/** The spoken track of the project is a recording someone uploaded. */
const hasUploadedVoice = computed(() => {
    const audio = result.value?.audio ?? props.project?.audio

    return Boolean(audio?.voice_file && !audio.spoken_narration)
})
/** How many clips the AI model films for the chosen length, and how long each is. */
const clipPlan = computed(() => {
    const offered = options.value.clip_seconds.filter((length) => length <= Math.ceil(seconds.value))
    const each = offered.length ? Math.max(...offered) : Math.min(...options.value.clip_seconds, Infinity)

    if (!Number.isFinite(each) || each <= 0) return { count: 0, each: 0 }

    return { count: Math.min(options.value.max_clips, Math.max(1, Math.ceil(seconds.value / each))), each }
})
const sceneTotal = computed(() => scenes.value.reduce((sum, scene) => sum + (Number(scene.seconds) || 0), 0))
/** Seconds by which the spoken track is longer than the video. */
const voiceOverflow = computed(() => {
    const spoken = result.value?.voice_seconds ?? 0
    const length = result.value?.seconds ?? 0

    return spoken > length + 0.3 ? Math.ceil(spoken - length) : 0
})
const reviewChanged = computed(() => {
    const stored = result.value

    if (!stored) return false

    return JSON.stringify(scenes.value) !== JSON.stringify(stored.scenes) || narration.value !== stored.audio.narration
})

onMounted(async () => {
    const project = props.project

    if (!project) {
        sound.value = options.value.voice ? 'narration' : options.value.music.length ? 'music' : 'silent'
        voice.value = options.value.voices[0] ?? ''
        music.value = sound.value === 'silent' ? '' : (options.value.music[0] ?? '')

        return
    }

    projectId.value = project.id
    name.value = project.name
    seconds.value = project.seconds
    briefing.value = project.briefing
    // Files the generator made itself mark a video made without own
    // pictures: clips for a video by AI, pictures for one from text alone.
    if (project.images.length > 0 && project.images.every((path) => fileName(path).startsWith('generated-'))) {
        source.value = project.images.every(isClip) ? 'ai' : 'text'
    } else {
        pictures.value = project.images.map((path) => ({ key: path, path, url: '' }))
    }
    voice.value = project.audio.voice || (options.value.voices[0] ?? '')
    music.value = project.audio.music
    musicVolume.value = project.audio.music_volume
    sound.value = soundOf(project)

    loadThumbnails(project.images)

    if (project.scenes.length > 0) {
        await showReview(project)
    }
})

onBeforeUnmount(() => {
    alive = false
    clearTimeout(pollTimer)

    for (const picture of pictures.value) {
        if (picture.file) URL.revokeObjectURL(picture.url)
    }
})

function soundOf(project: VideoProject): Sound {
    if (project.audio.voice_file) return project.audio.spoken_narration ? 'narration' : 'upload'
    if (project.audio.narration && options.value.voice) return 'narration'

    return project.audio.music ? 'music' : 'silent'
}

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

function isClip(path: string) {
    return path.toLowerCase().endsWith('.mp4')
}

function fileName(path: string) {
    return path.split('/').pop() ?? path
}

/** Stored pictures are shown through short-lived links, fetched once. */
async function loadThumbnails(paths: string[]) {
    for (const path of paths) {
        if (thumbnails.has(path) || isClip(path)) continue

        try {
            thumbnails.set(path, await createFilePreviewUrl(props.channel, path))
        } catch {
            // A picture that was removed from the storage shows its name only.
        }
    }
}

function thumbnail(path: string) {
    return thumbnails.get(path) ?? pictures.value.find((picture) => picture.path === path)?.url ?? ''
}

function addPictures(files: FileList | File[] | null | undefined) {
    const allowed = PICTURE_TYPES.split(',')

    for (const file of Array.from(files ?? [])) {
        if (pictures.value.length >= MAX_PICTURES) {
            indexStore.msgAlert('warning', t('video.tooManyPictures', { max: MAX_PICTURES }), 4)
            break
        }

        if (!allowed.some((type) => file.name.toLowerCase().endsWith(type))) {
            indexStore.msgAlert('warning', t('video.wrongPictureType', { name: file.name }), 4)
            continue
        }

        pictures.value.push({
            key: `${file.name}-${file.size}-${file.lastModified}-${pictures.value.length}`,
            url: URL.createObjectURL(file),
            file,
        })
    }
}

function pickPictures(event: Event) {
    const input = event.target as HTMLInputElement

    addPictures(input.files)
    input.value = ''
}

function dropPictures(event: DragEvent) {
    dragging.value = false
    addPictures(event.dataTransfer?.files)
}

function removePicture(index: number) {
    const [picture] = pictures.value.splice(index, 1)

    if (picture?.file) URL.revokeObjectURL(picture.url)
}

function movePicture(index: number, offset: number) {
    const target = index + offset

    if (target < 0 || target >= pictures.value.length) return

    const [picture] = pictures.value.splice(index, 1)

    if (picture) pictures.value.splice(target, 0, picture)
}

function pickFile(event: Event, target: 'voice' | 'music') {
    const input = event.target as HTMLInputElement
    const file = input.files?.[0]

    if (target === 'voice') {
        voiceFile.value = file
    } else {
        musicFile.value = file
        if (file) music.value = ''
    }
}

/** Scenes for a video without an AI script: every picture for the same time. */
function evenScenes(images: string[], length: number): VideoScene[] {
    return images.map((image) => ({
        image,
        seconds: length / images.length,
        motion: 'zoom_in',
        transition: 'fade',
        text: '',
        text_position: 'bottom',
        text_size: 'medium',
        text_color: '#ffffff',
        text_boxed: false,
    }))
}

function draftOf(project: VideoProject | undefined, images: string[]): VideoProjectDraft {
    const stored = project?.audio
    const keepsVoice =
        (sound.value === 'narration' && Boolean(stored?.spoken_narration)) ||
        (sound.value === 'upload' && !stored?.spoken_narration)

    return {
        name: name.value.trim(),
        seconds: seconds.value,
        briefing: briefing.value,
        images,
        // Scenes of a picture that was removed cannot be rendered any more.
        scenes: (project?.scenes ?? []).filter((scene) => images.includes(scene.image)),
        audio: {
            narration: sound.value === 'narration' ? (stored?.narration ?? '') : '',
            voice: voice.value,
            voice_file: keepsVoice ? (stored?.voice_file ?? '') : '',
            spoken_narration: keepsVoice ? (stored?.spoken_narration ?? '') : '',
            music: sound.value === 'silent' ? '' : music.value,
            music_volume: musicVolume.value,
        },
    }
}

/** Runs all steps from the description to the finished video. */
async function produce() {
    if (problem.value) {
        indexStore.msgAlert('warning', problem.value, 4)
        return
    }

    step.value = 'working'
    failure.value = ''
    progress.value = 0
    stage.value = 'pictures'

    try {
        // A video from text alone starts without pictures; the server makes
        // new ones together with the script.
        const fromText = source.value === 'text'
        const shown = source.value === 'pictures' ? pictures.value : []
        const storedPaths = shown.flatMap((picture) => (picture.path ? [picture.path] : []))
        let project = await videos.save(
            props.channel,
            projectId.value,
            draftOf(result.value ?? props.project, storedPaths),
        )

        projectId.value = project.id

        for (const picture of shown) {
            if (!picture.file) continue

            project = await videos.upload(props.channel, project.id, 'image', picture.file)
            picture.path = project.images[project.images.length - 1]
            picture.file = undefined
        }

        // The pictures were sent in the order they are shown; keep that
        // order even when stored and new pictures were mixed.
        const order = shown.flatMap((picture) => (picture.path ? [picture.path] : []))

        if (sound.value !== 'silent' && musicFile.value) {
            project = await videos.upload(props.channel, project.id, 'music', musicFile.value)
            music.value = project.audio.music
            musicFile.value = undefined
        }

        if (sound.value === 'upload' && voiceFile.value) {
            project = await videos.upload(props.channel, project.id, 'voice', voiceFile.value)
            voiceFile.value = undefined
        }

        if (JSON.stringify(order) !== JSON.stringify(project.images)) {
            project = await videos.save(props.channel, project.id, { ...draftOf(project, order) })
        }

        loadThumbnails(project.images)

        if (source.value === 'ai') {
            stage.value = 'clips'
            progress.value = 0

            await videos.generateClips(props.channel, project.id, sound.value === 'narration')

            const status = await waitForRender(project.id)

            if (status.state !== 'done') {
                throw new Error(status.error || t('video.clipsFailed'))
            }

            project = await videos.get(props.channel, project.id)
        } else if (options.value.script || fromText) {
            stage.value = 'script'
            project = await videos.writeScript(props.channel, project.id, sound.value === 'narration')
        } else if (project.scenes.length === 0) {
            project = await videos.save(props.channel, project.id, {
                ...draftOf(project, project.images),
                scenes: evenScenes(project.images, project.seconds),
            })
        }

        project = await speakIfNeeded(project)
        await renderAndShow(project)
    } catch (error) {
        fail(error)
    }
}

/** Speaks the narration when its text is new. */
async function speakIfNeeded(project: VideoProject): Promise<VideoProject> {
    const audio = project.audio
    const wanted = sound.value === 'narration' && options.value.voice && audio.narration.trim() !== ''

    if (!wanted || (audio.voice_file && audio.spoken_narration === audio.narration)) return project

    stage.value = 'voice'

    return videos.speak(props.channel, project.id)
}

async function renderAndShow(project: VideoProject) {
    stage.value = 'render'
    progress.value = 0

    await videos.render(props.channel, project.id)

    const status = await waitForRender(project.id)

    if (status.state !== 'done') {
        throw new Error(status.error || t('video.renderFailed'))
    }

    await showReview(await videos.get(props.channel, project.id))
    indexStore.msgAlert('success', t('video.ready'), 3)
}

function waitForRender(id: number): Promise<VideoRenderStatus> {
    return new Promise((resolve, reject) => {
        const poll = async () => {
            if (!alive) return

            try {
                const status = await videos.renderStatus(props.channel, id)

                progress.value = status.progress

                if (status.state === 'rendering') {
                    pollTimer = setTimeout(poll, POLL_MS)
                } else {
                    resolve(status)
                }
            } catch (error) {
                reject(error)
            }
        }

        poll()
    })
}

function fail(error: unknown) {
    failure.value = errorMessage(error)
    // What was stored so far is kept, so trying again continues from it.
    step.value = result.value ? 'review' : 'brief'
    indexStore.msgAlert('error', failure.value, 8)
}

async function showReview(project: VideoProject) {
    result.value = project
    scenes.value = project.scenes.map((scene) => ({ ...scene }))
    narration.value = project.audio.narration
    videoUrl.value = ''
    step.value = 'review'

    loadThumbnails(project.images)

    if (project.output) {
        try {
            videoUrl.value = await createFilePreviewUrl(props.channel, project.output)
        } catch {
            // The file was moved or deleted in the media browser.
        }
    }
}

/** Stores what was changed by hand and renders the video again. */
async function applyChanges() {
    const stored = result.value

    if (!stored) return

    step.value = 'working'
    failure.value = ''

    try {
        const draft = draftOf(stored, stored.images)
        let project = await videos.save(props.channel, stored.id, {
            ...draft,
            scenes: scenes.value,
            audio: { ...draft.audio, narration: sound.value === 'narration' ? narration.value : '' },
        })

        project = await speakIfNeeded(project)
        await renderAndShow(project)
    } catch (error) {
        fail(error)
    }
}

/** Lets the AI change the script as wished and renders the video again. */
async function redo() {
    const stored = result.value

    if (!stored) return

    step.value = 'working'
    failure.value = ''
    stage.value = 'script'

    try {
        let project = await videos.writeScript(props.channel, stored.id, sound.value === 'narration', wish.value)

        wish.value = ''
        project = await speakIfNeeded(project)
        await renderAndShow(project)
    } catch (error) {
        fail(error)
    }
}

/** Makes the video as long as its spoken track. */
function fitToVoice() {
    const spoken = result.value?.voice_seconds

    if (!spoken) return

    const length = Math.min(MAX_SECONDS, Math.ceil(spoken + 1))
    const factor = length / (sceneTotal.value || 1)

    seconds.value = length
    scenes.value = scenes.value.map((scene) => ({ ...scene, seconds: Math.round(scene.seconds * factor * 10) / 10 }))

    applyChanges()
}
</script>

<template>
    <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4">
        <div class="flex items-center gap-3">
            <button class="btn btn-sm btn-ghost" :disabled="step === 'working'" @click="emit('close')">
                <i class="bi-arrow-left" aria-hidden="true" />
                {{ t('video.backToList') }}
            </button>
            <ul class="steps steps-horizontal grow text-xs sm:text-sm">
                <li class="step step-primary">{{ t('video.stepBrief') }}</li>
                <li class="step" :class="{ 'step-primary': step !== 'brief' }">{{ t('video.stepReview') }}</li>
            </ul>
        </div>

        <!-- Step 1: what the video is about -->
        <form v-if="step === 'brief'" class="flex flex-col gap-4" @submit.prevent="produce">
            <div v-if="!options.script" class="alert alert-soft alert-info text-sm">
                <i class="bi-info-circle" aria-hidden="true" />
                <span>
                    {{
                        t(
                            source === 'ai'
                                ? 'video.noScriptServiceAi'
                                : source === 'text'
                                  ? 'video.noScriptServiceText'
                                  : 'video.noScriptService',
                        )
                    }}
                    <RouterLink v-if="authStore.role === 'global_admin'" :to="{ name: 'settings-ai' }" class="link">
                        {{ t('video.openAiSettings') }}
                    </RouterLink>
                    <template v-else>{{ t('video.askAdmin') }}</template>
                </span>
            </div>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('video.name') }}</legend>
                <input
                    v-model="name"
                    type="text"
                    class="input w-full"
                    maxlength="100"
                    :placeholder="t('video.namePlaceholder')"
                />
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('video.source') }}</legend>
                <div class="join">
                    <button
                        type="button"
                        class="btn join-item btn-sm"
                        :class="{ 'btn-primary': source === 'pictures' }"
                        :aria-pressed="source === 'pictures'"
                        @click="source = 'pictures'"
                    >
                        <i class="bi-images" aria-hidden="true" />
                        {{ t('video.sourcePictures') }}
                    </button>
                    <button
                        type="button"
                        class="btn join-item btn-sm"
                        :class="{ 'btn-primary': source === 'text' }"
                        :aria-pressed="source === 'text'"
                        @click="source = 'text'"
                    >
                        <i class="bi-fonts" aria-hidden="true" />
                        {{ t('video.sourceText') }}
                    </button>
                    <button
                        type="button"
                        class="btn join-item btn-sm"
                        :class="{ 'btn-primary': source === 'ai' }"
                        :aria-pressed="source === 'ai'"
                        @click="source = 'ai'"
                    >
                        <i class="bi-stars" aria-hidden="true" />
                        {{ t('video.sourceAi') }}
                    </button>
                </div>
                <p v-if="source === 'text'" class="label whitespace-normal">
                    {{ t(options.image ? 'video.sourceTextDrawn' : 'video.sourceTextPlain') }}
                </p>
                <p v-else-if="source === 'ai' && !options.video" class="label whitespace-normal text-warning">
                    {{ t('video.noVideoService') }}
                </p>
                <p v-else-if="source === 'ai'" class="label whitespace-normal">
                    {{ t('video.sourceAiHelp') }}
                    <strong v-if="clipPlan.each">
                        {{ t('video.clipPlan', { count: clipPlan.count, seconds: clipPlan.each }) }}
                    </strong>
                </p>
            </fieldset>

            <fieldset v-if="source === 'pictures'" class="fieldset">
                <legend class="fieldset-legend">{{ t('video.pictures') }}</legend>
                <label
                    class="flex cursor-pointer flex-col items-center gap-1 rounded-box border-2 border-dashed p-5 text-center text-sm transition-colors"
                    :class="
                        dragging
                            ? 'border-primary bg-primary/10'
                            : 'border-base-content/30 focus-within:border-primary hover:border-primary'
                    "
                    @dragover.prevent="dragging = true"
                    @dragleave.prevent="dragging = false"
                    @drop.prevent="dropPictures"
                >
                    <i class="bi-images text-3xl text-base-content/50" aria-hidden="true" />
                    <span class="font-bold">{{ t('video.dropPictures') }}</span>
                    <span class="text-xs text-base-content/70">{{ t('video.pictureTypes') }}</span>
                    <input
                        type="file"
                        class="sr-only"
                        multiple
                        :accept="PICTURE_TYPES"
                        :aria-label="t('video.dropPictures')"
                        @change="pickPictures"
                    />
                </label>

                <ul v-if="pictures.length" class="mt-2 grid grid-cols-2 gap-2 sm:grid-cols-4 lg:grid-cols-6">
                    <li
                        v-for="(picture, index) in pictures"
                        :key="picture.key"
                        class="group relative overflow-hidden rounded-box border border-base-content/20 bg-base-200"
                    >
                        <img
                            v-if="picture.url || (picture.path && thumbnails.get(picture.path))"
                            :src="picture.url || thumbnails.get(picture.path ?? '')"
                            :alt="t('video.pictureNumber', { number: index + 1 })"
                            class="aspect-video w-full object-contain"
                        />
                        <div v-else class="flex aspect-video items-center justify-center p-1 text-center text-xs">
                            {{ fileName(picture.path ?? '') }}
                        </div>
                        <span class="absolute top-1 left-1 badge badge-sm badge-neutral">{{ index + 1 }}</span>
                        <div class="flex justify-between bg-base-100/90 px-1">
                            <span>
                                <button
                                    type="button"
                                    class="btn btn-ghost btn-xs"
                                    :disabled="index === 0"
                                    :title="t('video.moveEarlier')"
                                    :aria-label="t('video.moveEarlier')"
                                    @click="movePicture(index, -1)"
                                >
                                    <i class="bi-arrow-left" aria-hidden="true" />
                                </button>
                                <button
                                    type="button"
                                    class="btn btn-ghost btn-xs"
                                    :disabled="index === pictures.length - 1"
                                    :title="t('video.moveLater')"
                                    :aria-label="t('video.moveLater')"
                                    @click="movePicture(index, 1)"
                                >
                                    <i class="bi-arrow-right" aria-hidden="true" />
                                </button>
                            </span>
                            <button
                                type="button"
                                class="btn btn-ghost btn-xs"
                                :title="t('video.removePicture')"
                                :aria-label="t('video.removePicture')"
                                @click="removePicture(index)"
                            >
                                <i class="bi-x-lg" aria-hidden="true" />
                            </button>
                        </div>
                    </li>
                </ul>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">
                    {{ t(source === 'ai' ? 'video.briefingAi' : 'video.briefing') }}
                </legend>
                <textarea
                    v-model="briefing"
                    class="textarea h-28 w-full"
                    maxlength="4000"
                    :placeholder="t(source === 'ai' ? 'video.briefingAiPlaceholder' : 'video.briefingPlaceholder')"
                />
                <p class="label whitespace-normal">
                    {{
                        t(
                            source === 'ai'
                                ? 'video.briefingHelpAi'
                                : source === 'text'
                                  ? 'video.briefingHelpText'
                                  : 'video.briefingHelp',
                        )
                    }}
                </p>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('video.length') }}</legend>
                <div class="flex flex-wrap items-center gap-2">
                    <div class="join">
                        <button
                            v-for="length in LENGTHS"
                            :key="length"
                            type="button"
                            class="btn join-item btn-sm"
                            :class="{ 'btn-primary': seconds === length }"
                            @click="seconds = length"
                        >
                            {{ t('video.secondsShort', { seconds: length }) }}
                        </button>
                    </div>
                    <label class="input input-sm w-36" :class="{ 'input-primary': customLength }">
                        <span class="label">{{ t('video.otherLength') }}</span>
                        <input v-model.number="seconds" type="number" :min="MIN_SECONDS" :max="MAX_SECONDS" />
                        <span>s</span>
                    </label>
                </div>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('video.sound') }}</legend>
                <div class="flex flex-col gap-2">
                    <label class="fieldset-label text-base-content">
                        <input
                            v-model="sound"
                            type="radio"
                            class="radio radio-sm"
                            value="narration"
                            :disabled="!options.voice"
                        />
                        {{ t('video.soundNarration') }}
                        <span v-if="!options.voice" class="text-xs text-base-content/60">
                            ({{ t('video.noVoiceService') }})
                        </span>
                    </label>
                    <label class="fieldset-label text-base-content">
                        <input v-model="sound" type="radio" class="radio radio-sm" value="upload" />
                        {{ t('video.soundUpload') }}
                    </label>
                    <label class="fieldset-label text-base-content">
                        <input v-model="sound" type="radio" class="radio radio-sm" value="music" />
                        {{ t('video.soundMusic') }}
                    </label>
                    <label class="fieldset-label text-base-content">
                        <input v-model="sound" type="radio" class="radio radio-sm" value="silent" />
                        {{ t('video.soundSilent') }}
                    </label>
                </div>

                <div v-if="sound !== 'silent'" class="mt-3 grid gap-3 sm:grid-cols-2">
                    <label v-if="sound === 'narration'" class="flex flex-col gap-1">
                        <span class="text-xs font-bold">{{ t('video.voice') }}</span>
                        <select v-model="voice" class="select select-sm w-full" :aria-label="t('video.voice')">
                            <option v-for="item in options.voices" :key="item" :value="item">{{ item }}</option>
                        </select>
                    </label>
                    <label v-if="sound === 'upload'" class="flex flex-col gap-1">
                        <span class="text-xs font-bold">{{ t('video.audioFile') }}</span>
                        <input
                            type="file"
                            class="file-input file-input-sm w-full"
                            :accept="AUDIO_TYPES"
                            @change="pickFile($event, 'voice')"
                        />
                        <span v-if="hasUploadedVoice && !voiceFile" class="text-xs text-base-content/70">
                            {{ t('video.audioKept') }}
                        </span>
                    </label>
                    <div class="flex flex-col gap-1">
                        <span class="text-xs font-bold">
                            {{ t(sound === 'music' ? 'video.music' : 'video.musicOptional') }}
                        </span>
                        <select
                            v-model="music"
                            class="select select-sm w-full"
                            :aria-label="t('video.music')"
                            :disabled="Boolean(musicFile)"
                        >
                            <option value="">{{ t(musicFile ? 'video.musicNew' : 'video.musicNone') }}</option>
                            <option v-for="item in options.music" :key="item" :value="item">
                                {{ fileName(item) }}
                            </option>
                        </select>
                        <input
                            type="file"
                            class="file-input file-input-sm w-full"
                            :accept="AUDIO_TYPES"
                            :aria-label="t('video.musicUpload')"
                            @change="pickFile($event, 'music')"
                        />
                        <span class="text-xs text-base-content/70">{{ t('video.musicHelp') }}</span>
                    </div>
                    <label v-if="music || musicFile" class="flex flex-col gap-1">
                        <span class="text-xs font-bold">
                            {{ t('video.musicVolume', { percent: Math.round(musicVolume * 100) }) }}
                        </span>
                        <input
                            v-model.number="musicVolume"
                            type="range"
                            class="range range-sm"
                            min="0"
                            max="1"
                            step="0.05"
                        />
                    </label>
                </div>
            </fieldset>

            <div class="flex flex-wrap items-center justify-end gap-3">
                <span v-if="problem" class="text-sm text-base-content/70">{{ problem }}</span>
                <button type="submit" class="btn btn-primary" :disabled="Boolean(problem)">
                    <i class="bi-magic" aria-hidden="true" />
                    {{ t(result ? 'video.makeAgain' : 'video.make') }}
                </button>
            </div>
        </form>

        <!-- Working: the steps that run, with the one in progress -->
        <div v-else-if="step === 'working'" class="flex flex-col items-center gap-5 py-10" aria-live="polite">
            <span class="loading loading-spinner loading-lg" aria-hidden="true" />
            <ul class="flex flex-col gap-2 text-sm">
                <li
                    v-for="item in stages"
                    :key="item"
                    class="flex items-center gap-2"
                    :class="{ 'font-bold': item === stage, 'text-base-content/50': item !== stage }"
                >
                    <i
                        :class="
                            stages.indexOf(item) < stages.indexOf(stage)
                                ? 'bi-check-circle-fill text-success'
                                : item === stage
                                  ? 'bi-arrow-right-circle-fill text-primary'
                                  : 'bi-circle'
                        "
                        aria-hidden="true"
                    />
                    {{ t(item === 'script' && source === 'text' ? 'video.stage.scriptText' : `video.stage.${item}`) }}
                    <span v-if="item === stage && (item === 'render' || item === 'clips')">
                        {{ Math.round(progress * 100) }}%
                    </span>
                </li>
            </ul>
            <progress
                v-if="stage === 'render' || stage === 'clips'"
                class="progress w-full max-w-md progress-primary"
                :value="progress"
                max="1"
            />
            <p class="max-w-md text-center text-xs text-base-content/70">
                {{ t(stage === 'clips' ? 'video.clipsHelp' : 'video.workingHelp') }}
            </p>
        </div>

        <!-- Step 2: watch, correct, done -->
        <div v-else-if="result" class="flex flex-col gap-4">
            <div v-if="failure" class="alert alert-soft alert-error text-sm">
                <i class="bi-exclamation-triangle" aria-hidden="true" />
                <span>{{ failure }}</span>
            </div>

            <div class="grid gap-4 lg:grid-cols-2">
                <div class="flex flex-col gap-2">
                    <video v-if="videoUrl" :src="videoUrl" controls class="w-full rounded-box bg-black" />
                    <div
                        v-else
                        class="flex aspect-video items-center justify-center rounded-box bg-base-200 p-4 text-center text-sm text-base-content/70"
                    >
                        {{ t('video.notRendered') }}
                    </div>

                    <p v-if="result.output" class="text-sm">
                        <i class="bi-check-circle-fill text-success" aria-hidden="true" />
                        {{ t('video.savedAs') }}
                        <span class="font-mono text-xs break-all">{{ result.output }}</span>
                    </p>
                    <p v-if="result.output" class="text-xs text-base-content/70">{{ t('video.onAirHelp') }}</p>

                    <div v-if="voiceOverflow" class="alert alert-soft alert-warning text-sm">
                        <i class="bi-exclamation-triangle" aria-hidden="true" />
                        <span>{{ t('video.voiceTooLong', { seconds: voiceOverflow }) }}</span>
                        <button class="btn btn-sm" @click="fitToVoice">{{ t('video.fitToVoice') }}</button>
                    </div>
                </div>

                <div class="flex flex-col gap-3">
                    <p class="text-sm text-base-content/70">
                        {{ t(source === 'ai' ? 'video.reviewHelpAi' : 'video.reviewHelp') }}
                    </p>

                    <ol class="flex flex-col gap-2">
                        <li
                            v-for="(scene, index) in scenes"
                            :key="index"
                            class="flex flex-col gap-2 rounded-box border border-base-content/20 p-2"
                        >
                            <div class="flex items-center gap-2">
                                <span
                                    v-if="isClip(scene.image)"
                                    class="flex h-12 w-20 shrink-0 items-center justify-center rounded bg-base-200"
                                    :title="t('video.clipNumber', { number: index + 1 })"
                                >
                                    <i class="bi-film text-xl" aria-hidden="true" />
                                </span>
                                <img
                                    v-else-if="thumbnail(scene.image)"
                                    :src="thumbnail(scene.image)"
                                    :alt="t('video.pictureNumber', { number: index + 1 })"
                                    class="h-12 w-20 shrink-0 rounded bg-base-200 object-contain"
                                />
                                <input
                                    v-model="scene.text"
                                    type="text"
                                    class="input input-sm grow"
                                    maxlength="200"
                                    :aria-label="t('video.sceneText', { number: index + 1 })"
                                    :placeholder="t('video.sceneTextPlaceholder')"
                                />
                                <label class="input input-sm w-24 shrink-0">
                                    <input
                                        v-model.number="scene.seconds"
                                        type="number"
                                        min="1"
                                        step="0.5"
                                        :aria-label="t('video.sceneSeconds', { number: index + 1 })"
                                    />
                                    <span>s</span>
                                </label>
                            </div>
                            <div v-if="detailsOpen" class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                                <select
                                    v-model="scene.text_position"
                                    class="select select-xs"
                                    :aria-label="t('video.textPosition')"
                                >
                                    <option value="top">{{ t('video.position.top') }}</option>
                                    <option value="center">{{ t('video.position.center') }}</option>
                                    <option value="bottom">{{ t('video.position.bottom') }}</option>
                                </select>
                                <select
                                    v-model="scene.text_size"
                                    class="select select-xs"
                                    :aria-label="t('video.textSize')"
                                >
                                    <option value="small">{{ t('video.size.small') }}</option>
                                    <option value="medium">{{ t('video.size.medium') }}</option>
                                    <option value="large">{{ t('video.size.large') }}</option>
                                </select>
                                <select v-model="scene.motion" class="select select-xs" :aria-label="t('video.motion')">
                                    <option value="none">{{ t('video.motions.none') }}</option>
                                    <option value="zoom_in">{{ t('video.motions.zoom_in') }}</option>
                                    <option value="zoom_out">{{ t('video.motions.zoom_out') }}</option>
                                    <option value="pan_left">{{ t('video.motions.pan_left') }}</option>
                                    <option value="pan_right">{{ t('video.motions.pan_right') }}</option>
                                </select>
                                <select
                                    v-model="scene.transition"
                                    class="select select-xs"
                                    :disabled="index === 0"
                                    :aria-label="t('video.transition')"
                                >
                                    <option value="cut">{{ t('video.transitions.cut') }}</option>
                                    <option value="fade">{{ t('video.transitions.fade') }}</option>
                                    <option value="slide">{{ t('video.transitions.slide') }}</option>
                                    <option value="wipe">{{ t('video.transitions.wipe') }}</option>
                                    <option value="zoom">{{ t('video.transitions.zoom') }}</option>
                                </select>
                                <label class="flex items-center gap-2 text-xs">
                                    <input
                                        v-model="scene.text_color"
                                        type="color"
                                        class="h-6 w-8"
                                        :aria-label="t('video.textColor')"
                                    />
                                    {{ t('video.textColor') }}
                                </label>
                                <label class="flex items-center gap-2 text-xs">
                                    <input v-model="scene.text_boxed" type="checkbox" class="checkbox checkbox-xs" />
                                    {{ t('video.textBoxed') }}
                                </label>
                            </div>
                        </li>
                    </ol>

                    <button class="btn self-start btn-ghost btn-xs" @click="detailsOpen = !detailsOpen">
                        <i :class="detailsOpen ? 'bi-chevron-up' : 'bi-sliders'" aria-hidden="true" />
                        {{ t(detailsOpen ? 'video.hideDetails' : 'video.showDetails') }}
                    </button>

                    <fieldset v-if="sound === 'narration'" class="fieldset">
                        <legend class="fieldset-legend">{{ t('video.narration') }}</legend>
                        <textarea v-model="narration" class="textarea h-28 w-full" maxlength="4000" />
                    </fieldset>

                    <button class="btn self-end btn-primary btn-sm" :disabled="!reviewChanged" @click="applyChanges">
                        <i class="bi-arrow-repeat" aria-hidden="true" />
                        {{ t('video.applyChanges') }}
                    </button>

                    <fieldset v-if="options.script && source !== 'ai'" class="fieldset rounded-box bg-base-200 p-3">
                        <legend class="fieldset-legend">{{ t('video.redoTitle') }}</legend>
                        <div class="flex gap-2">
                            <input
                                v-model="wish"
                                type="text"
                                class="input input-sm grow"
                                maxlength="500"
                                :placeholder="t('video.wishPlaceholder')"
                                @keydown.enter.prevent="wish.trim() && redo()"
                            />
                            <button class="btn btn-sm" :disabled="!wish.trim()" @click="redo">
                                <i class="bi-magic" aria-hidden="true" />
                                {{ t('video.redo') }}
                            </button>
                        </div>
                    </fieldset>
                </div>
            </div>

            <div class="flex flex-wrap justify-between gap-2 border-t border-base-content/20 pt-3">
                <button class="btn btn-sm btn-ghost" @click="step = 'brief'">
                    <i class="bi-pencil" aria-hidden="true" />
                    {{ t('video.changeBrief') }}
                </button>
                <div class="flex gap-2">
                    <RouterLink v-if="result.output" :to="{ name: 'player' }" class="btn btn-sm">
                        <i class="bi-play-btn" aria-hidden="true" />
                        {{ t('video.openPlayer') }}
                    </RouterLink>
                    <button class="btn btn-sm btn-primary" @click="emit('close')">
                        <i class="bi-check-lg" aria-hidden="true" />
                        {{ t('video.done') }}
                    </button>
                </div>
            </div>
        </div>
    </div>
</template>
