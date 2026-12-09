<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { createFilePreviewUrl, downloadFile } from '@/composables/fileAccess'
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
/** A reference picture: stored on the server, or still to be sent. */
type Picture = { key: string; url: string; path?: string; file?: File }
type Stage = 'clips' | 'voice' | 'render'

const LENGTHS = [8, 16, 30]
const MIN_SECONDS = 2
const MAX_SECONDS = 120
const MAX_PICTURES = 4
const PICTURE_TYPES = '.jpg,.jpeg,.png,.webp'
const AUDIO_TYPES = '.mp3,.wav,.m4a,.aac,.ogg,.flac'
const POLL_MS = 2000

const { t, locale } = useI18n()
const authStore = useAuth()
const indexStore = useIndex()
const videos = useVideoProjects()

const step = ref<'brief' | 'working' | 'studio'>('brief')
const projectId = ref(0)
const name = ref('')
const seconds = ref(8)
const briefing = ref('')
const pictures = ref<Picture[]>([])
const sound = ref<Sound>('silent')
const voice = ref('')
const voiceFile = ref<File>()
/** How the AI voice speaks, and the recording whose voice it uses. */
const voiceStyle = ref('')
const voiceSample = ref('')
const sampleFile = ref<File>()
const sampleAllowed = ref(false)
const music = ref('')
const musicFile = ref<File>()
const musicVolume = ref(0.5)
const dragging = ref(false)

const stage = ref<Stage>('clips')
const progress = ref(0)
const failure = ref('')

// What the studio shows and edits.
const result = ref<VideoProject>()
const scenes = ref<VideoScene[]>([])
const narration = ref('')
const videoUrl = ref('')
const thumbnails = reactive(new Map<string, string>())
const detailsOpen = ref(false)

// The forms that film: a new scene, a scene again, a wish.
const newPrompt = ref('')
const newPosition = ref(-1)
const newSeconds = ref(0)
const refilming = ref(-1)
const refilmPrompt = ref('')
const wish = ref('')

let pollTimer: ReturnType<typeof setTimeout> | undefined
let alive = true

const options = computed(() => videos.options)
const customLength = computed(() => !LENGTHS.includes(seconds.value))
const stages = computed<Stage[]>(() => {
    const list: Stage[] = ['clips']

    if (sound.value === 'narration' && options.value.voice) list.push('voice')

    list.push('render')

    return list
})
/** The spoken track of the project is a recording someone uploaded. */
const hasUploadedVoice = computed(() => {
    const audio = result.value?.audio ?? props.project?.audio

    return Boolean(audio?.voice_file && !audio.spoken_narration)
})
/** Why the video cannot be filmed yet; empty when it can. */
const problem = computed(() => {
    if (!options.value.video) return t('video.noVideoService')
    if (!name.value.trim()) return t('video.needName')
    if (!briefing.value.trim()) return t('video.needBriefing')
    if (!(seconds.value >= MIN_SECONDS && seconds.value <= MAX_SECONDS)) {
        return t('video.needLength', { min: MIN_SECONDS, max: MAX_SECONDS })
    }
    if (sound.value === 'narration' && !voice.value && !voiceSample.value && !sampleFile.value) {
        return t('video.needVoice')
    }
    if (sound.value === 'narration' && sampleFile.value && !sampleAllowed.value) return t('video.needSampleConsent')
    if (sound.value === 'upload' && !voiceFile.value && !hasUploadedVoice.value) return t('video.needAudioFile')
    if (sound.value === 'music' && !music.value && !musicFile.value) return t('video.needMusic')

    return ''
})
/** The clip length the model films for a wanted length. */
function clipLength(wanted: number) {
    const offered = options.value.clip_seconds

    if (offered.length === 0) return 0

    const fitting = offered.filter((length) => length <= Math.ceil(wanted))

    return fitting.length ? Math.max(...fitting) : Math.min(...offered)
}
/** How many clips the model films for the chosen length, and how long each is. */
const clipPlan = computed(() => {
    const each = clipLength(seconds.value)

    if (!each) return { count: 0, each: 0 }

    return { count: Math.min(options.value.max_clips, Math.max(1, Math.ceil(seconds.value / each))), each }
})
/** The speech model names its languages, and the language of this page is not among them. */
const languageMissing = computed(() => {
    const offered = options.value.voice_languages.map((language) => language.toLowerCase().split('-')[0])
    const wanted = locale.value.toLowerCase().split('-')[0]

    return offered.length > 0 && !offered.includes(wanted)
})
const longestClip = computed(() => Math.max(0, ...options.value.clip_seconds))
const sceneLength = computed(() => newSeconds.value || longestClip.value)
const canAddScene = computed(() => scenes.value.length < options.value.max_scenes)
/** Seconds by which the spoken track is longer than the video. */
const voiceOverflow = computed(() => {
    const spoken = result.value?.voice_seconds ?? 0
    const length = result.value?.seconds ?? 0

    return spoken > length + 0.3 ? Math.ceil(spoken - length) : 0
})
/** Texts, order or scenes were changed here and are not in the video yet. */
const studioChanged = computed(() => {
    const stored = result.value

    if (!stored) return false

    const references = pictures.value.flatMap((picture) => (picture.path ? [picture.path] : []))

    return (
        JSON.stringify(scenes.value) !== JSON.stringify(stored.scenes) ||
        narration.value !== stored.audio.narration ||
        // What the first step holds: name, reference pictures and sound.
        name.value.trim() !== stored.name ||
        JSON.stringify(references) !== JSON.stringify(stored.images) ||
        pictures.value.some((picture) => picture.file) ||
        sound.value !== soundOf(stored) ||
        (sound.value !== 'silent' && music.value !== stored.audio.music) ||
        (Boolean(stored.audio.music) && musicVolume.value !== stored.audio.music_volume) ||
        Boolean(musicFile.value || voiceFile.value || sampleFile.value) ||
        (sound.value === 'narration' && Boolean(stored.audio.spoken_as) && speaking() !== stored.audio.spoken_as)
    )
})

onMounted(async () => {
    const project = props.project

    voice.value = options.value.voices[0] ?? ''

    if (!project) {
        voiceStyle.value = t('video.voiceStyleDefault')
        seconds.value = clipLength(8) || 8
        sound.value = options.value.voice && options.value.script ? 'narration' : 'silent'

        return
    }

    readProject(project)

    if (project.scenes.length > 0) {
        await showStudio(project)
    }
})

onBeforeUnmount(() => {
    alive = false
    clearTimeout(pollTimer)

    for (const picture of pictures.value) {
        if (picture.file) URL.revokeObjectURL(picture.url)
    }
})

function readProject(project: VideoProject) {
    projectId.value = project.id
    name.value = project.name
    seconds.value = Math.round(project.seconds)
    briefing.value = project.briefing
    pictures.value = project.images.map((path) => ({ key: path, path, url: '' }))
    voice.value = project.audio.voice || (options.value.voices[0] ?? '')
    voiceStyle.value = project.audio.voice_style
    voiceSample.value = project.audio.voice_sample
    music.value = project.audio.music
    musicVolume.value = project.audio.music_volume

    sound.value = soundOf(project)

    loadThumbnails(project.images)
}

function soundOf(project: VideoProject): Sound {
    if (project.audio.voice_file) return project.audio.spoken_narration ? 'narration' : 'upload'
    if (project.audio.narration && options.value.voice) return 'narration'

    return project.audio.music ? 'music' : 'silent'
}

function errorMessage(error: unknown) {
    return error instanceof Error ? error.message : String(error)
}

function fileName(path: string) {
    return path.split('/').pop() ?? path
}

function money(amount: number) {
    return new Intl.NumberFormat(locale.value, { style: 'currency', currency: 'USD' }).format(amount)
}

/** What filming some seconds of video costs by the price list; empty when unknown. */
function estimate(filmed: number) {
    const price = options.value.clip_price

    return price && filmed > 0 ? t('video.costEstimate', { cost: money(price * filmed) }) : ''
}

/** Stored pictures are shown through short-lived links, fetched once. */
async function loadThumbnails(paths: string[]) {
    for (const path of paths) {
        if (thumbnails.has(path)) continue

        try {
            thumbnails.set(path, await createFilePreviewUrl(props.channel, path))
        } catch {
            // A picture that was removed from the storage shows its name only.
        }
    }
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

/** What the narration is spoken with, as the server notes it. */
function speaking() {
    return `${voice.value}\n${voiceStyle.value}\n${voiceSample.value}`
}

async function download(path: string) {
    try {
        await downloadFile(props.channel, path)
    } catch (error) {
        indexStore.msgAlert('error', errorMessage(error), 5)
    }
}

function pickFile(event: Event, target: 'voice' | 'music' | 'sample') {
    const input = event.target as HTMLInputElement
    const file = input.files?.[0]

    if (target === 'voice') {
        voiceFile.value = file
    } else if (target === 'sample') {
        sampleFile.value = file
        sampleAllowed.value = false
        if (file) voiceSample.value = ''
    } else {
        musicFile.value = file
        if (file) music.value = ''
    }
}

/** What is stored of a project, with the sound chosen here. */
function draftOf(project: VideoProject | undefined, images: string[], kept: VideoScene[]): VideoProjectDraft {
    const stored = project?.audio
    const keepsVoice =
        (sound.value === 'narration' && Boolean(stored?.spoken_narration)) ||
        (sound.value === 'upload' && !stored?.spoken_narration)

    return {
        name: name.value.trim(),
        seconds: seconds.value,
        briefing: briefing.value,
        images,
        scenes: kept,
        audio: {
            narration: sound.value === 'narration' ? (stored?.narration ?? '') : '',
            voice: voice.value,
            voice_file: keepsVoice ? (stored?.voice_file ?? '') : '',
            spoken_narration: keepsVoice ? (stored?.spoken_narration ?? '') : '',
            voice_style: voiceStyle.value.trim(),
            voice_sample: voiceSample.value,
            spoken_as: keepsVoice ? (stored?.spoken_as ?? '') : '',
            music: sound.value === 'silent' ? '' : music.value,
            music_volume: musicVolume.value,
        },
    }
}

/** Sends what was written and chosen in the first step, without filming. */
async function storeBrief(kept: VideoScene[]): Promise<VideoProject> {
    const stored = pictures.value.flatMap((picture) => (picture.path ? [picture.path] : []))
    let project = await videos.save(
        props.channel,
        projectId.value,
        draftOf(result.value ?? props.project, stored, kept),
    )

    projectId.value = project.id

    for (const picture of pictures.value) {
        if (!picture.file) continue

        project = await videos.upload(props.channel, project.id, 'image', picture.file)
        picture.path = project.images[project.images.length - 1]
        picture.file = undefined
    }

    if (sound.value !== 'silent' && musicFile.value) {
        project = await videos.upload(props.channel, project.id, 'music', musicFile.value)
        music.value = project.audio.music
        musicFile.value = undefined
    }

    if (sound.value === 'narration' && sampleFile.value) {
        project = await videos.upload(props.channel, project.id, 'sample', sampleFile.value)
        voiceSample.value = project.audio.voice_sample
        sampleFile.value = undefined
    }

    if (sound.value === 'upload' && voiceFile.value) {
        project = await videos.upload(props.channel, project.id, 'voice', voiceFile.value)
        voiceFile.value = undefined
    }

    loadThumbnails(project.images)

    return project
}

function startWorking(first: Stage) {
    step.value = 'working'
    failure.value = ''
    progress.value = 0
    stage.value = first
}

/** Films the whole video from the description. */
async function produce() {
    if (problem.value) {
        indexStore.msgAlert('warning', problem.value, 4)
        return
    }

    const replaces = result.value?.scenes.length ?? 0

    if (replaces > 0 && !window.confirm(t('video.filmAgainConfirm', { count: replaces }))) return

    startWorking('clips')

    try {
        const project = await storeBrief([])

        await videos.generateClips(props.channel, project.id, sound.value === 'narration')
        await finishFilming(project.id)
    } catch (error) {
        await fail(error)
    }
}

/** Waits for the clips, then speaks the narration and puts the video together. */
async function finishFilming(id: number) {
    const status = await waitForJob(id)

    if (status.state !== 'done') {
        throw new Error(status.error || t('video.clipsFailed'))
    }

    await speakAndRender(await videos.get(props.channel, id))
}

async function speakAndRender(project: VideoProject) {
    const audio = project.audio
    const wanted = sound.value === 'narration' && options.value.voice && audio.narration.trim() !== ''

    const spoken = audio.voice_file && audio.spoken_narration === audio.narration && audio.spoken_as === speaking()

    if (wanted && !spoken) {
        stage.value = 'voice'
        project = await videos.speak(props.channel, project.id)
    }

    stage.value = 'render'
    progress.value = 0

    await videos.render(props.channel, project.id)

    const status = await waitForJob(project.id)

    if (status.state !== 'done') {
        throw new Error(status.error || t('video.renderFailed'))
    }

    await videos.load(props.channel)
    await showStudio(await videos.get(props.channel, project.id))
    indexStore.msgAlert('success', t('video.ready'), 3)
}

function waitForJob(id: number): Promise<VideoRenderStatus> {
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

async function fail(error: unknown) {
    failure.value = errorMessage(error)
    indexStore.msgAlert('error', failure.value, 10)

    // Clips that were finished before the failure are kept with the project.
    try {
        if (projectId.value) {
            await videos.load(props.channel)

            const project = await videos.get(props.channel, projectId.value)

            if (project.scenes.length > 0) {
                await showStudio(project)
                return
            }
        }
    } catch {
        // The first step is shown below.
    }

    step.value = 'brief'
}

async function showStudio(project: VideoProject) {
    result.value = project
    scenes.value = project.scenes.map((scene) => ({ ...scene }))
    narration.value = project.audio.narration
    videoUrl.value = ''
    refilming.value = -1
    newPosition.value = -1
    step.value = 'studio'

    readProject(project)

    if (project.output) {
        try {
            videoUrl.value = await createFilePreviewUrl(props.channel, project.output)
        } catch {
            // The file was moved or deleted in the media browser.
        }
    }
}

/** Stores the texts, the order, the narration and the sound as they are edited. */
async function storeStudio(): Promise<VideoProject> {
    const project = await storeBrief(scenes.value)
    const wanted = sound.value === 'narration' ? narration.value : ''

    if (project.audio.narration === wanted) return project

    return videos.save(props.channel, project.id, {
        name: project.name,
        seconds: project.seconds,
        briefing: project.briefing,
        images: project.images,
        scenes: project.scenes,
        audio: { ...project.audio, narration: wanted },
    })
}

/** Puts the video together again with what was changed here. Films nothing. */
async function applyChanges() {
    if (!result.value || scenes.value.length === 0) return

    startWorking(sound.value === 'narration' && options.value.voice ? 'voice' : 'render')

    try {
        await speakAndRender(await storeStudio())
    } catch (error) {
        await fail(error)
    }
}

function moveScene(index: number, offset: number) {
    const target = index + offset

    if (target < 0 || target >= scenes.value.length) return

    const [scene] = scenes.value.splice(index, 1)

    if (scene) scenes.value.splice(target, 0, scene)
}

function removeScene(index: number) {
    if (scenes.value.length <= 1) return
    if (!window.confirm(t('video.removeSceneConfirm', { number: index + 1 }))) return

    scenes.value.splice(index, 1)
}

function openRefilm(index: number) {
    refilming.value = refilming.value === index ? -1 : index
    refilmPrompt.value = scenes.value[index]?.prompt ?? ''
}

/** Films one clip: a new scene, or a scene again from a changed description. */
async function filmScene(prompt: string, position: number | undefined, replace: boolean, length?: number) {
    if (!result.value || !prompt.trim()) return

    startWorking('clips')

    try {
        // Texts and order that were edited here go along.
        const project = studioChanged.value ? await storeStudio() : result.value

        await videos.filmScene(props.channel, project.id, {
            prompt,
            position,
            replace,
            seconds: length || undefined,
        })
        newPrompt.value = ''
        await finishFilming(project.id)
    } catch (error) {
        await fail(error)
    }
}

/** Lets the AI change the video as wished; it films only what changes. */
async function revise() {
    if (!result.value || !wish.value.trim()) return

    startWorking('clips')

    try {
        const project = studioChanged.value ? await storeStudio() : result.value

        await videos.revise(props.channel, project.id, wish.value)
        wish.value = ''
        await finishFilming(project.id)
    } catch (error) {
        await fail(error)
    }
}
</script>

<template>
    <div class="mx-auto flex w-full max-w-6xl flex-col gap-4 p-4">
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

        <!-- Step 1: what the video shows -->
        <form v-if="step === 'brief'" class="flex flex-col gap-4" @submit.prevent="produce">
            <div v-if="failure" class="alert alert-soft alert-error text-sm">
                <i class="bi-exclamation-triangle" aria-hidden="true" />
                <span>{{ failure }}</span>
            </div>

            <div v-if="!options.video || !options.script" class="alert alert-soft alert-info text-sm">
                <i class="bi-info-circle" aria-hidden="true" />
                <span>
                    {{ t(options.video ? 'video.noScriptServiceAi' : 'video.noVideoService') }}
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
                <legend class="fieldset-legend">{{ t('video.briefingAi') }}</legend>
                <textarea
                    v-model="briefing"
                    class="textarea h-28 w-full"
                    maxlength="4000"
                    :placeholder="t('video.briefingAiPlaceholder')"
                />
                <p class="label whitespace-normal">{{ t('video.briefingHelpAi') }}</p>
            </fieldset>

            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('video.references') }}</legend>
                <label
                    class="flex cursor-pointer flex-col items-center gap-1 rounded-box border-2 border-dashed p-4 text-center text-sm transition-colors"
                    :class="
                        dragging
                            ? 'border-primary bg-primary/10'
                            : 'border-base-content/30 focus-within:border-primary hover:border-primary'
                    "
                    @dragover.prevent="dragging = true"
                    @dragleave.prevent="dragging = false"
                    @drop.prevent="dropPictures"
                >
                    <i class="bi-images text-2xl text-base-content/50" aria-hidden="true" />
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
                <p class="label whitespace-normal">{{ t('video.referencesHelp') }}</p>

                <ul v-if="pictures.length" class="mt-1 grid grid-cols-2 gap-2 sm:grid-cols-4">
                    <li
                        v-for="(picture, index) in pictures"
                        :key="picture.key"
                        class="relative overflow-hidden rounded-box border border-base-content/20 bg-base-200"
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
                        <button
                            type="button"
                            class="btn absolute top-1 right-1 btn-circle btn-xs"
                            :title="t('video.removePicture')"
                            :aria-label="t('video.removePicture')"
                            @click="removePicture(index)"
                        >
                            <i class="bi-x-lg" aria-hidden="true" />
                        </button>
                    </li>
                </ul>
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
                <p v-if="clipPlan.each" class="label whitespace-normal">
                    {{ t('video.clipPlan', { count: clipPlan.count, seconds: clipPlan.each }) }}
                    <strong>{{ estimate(clipPlan.count * clipPlan.each) }}</strong>
                </p>
                <p class="label whitespace-normal">{{ t('video.lengthHelp') }}</p>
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
                    <label
                        v-if="sound === 'narration' && options.voice_style"
                        class="flex flex-col gap-1 sm:col-span-2"
                    >
                        <span class="text-xs font-bold">{{ t('video.voiceStyle') }}</span>
                        <textarea v-model="voiceStyle" class="textarea h-16 w-full textarea-sm" maxlength="500" />
                        <span class="text-xs text-base-content/70">{{ t('video.voiceStyleHelp') }}</span>
                    </label>
                    <p v-if="sound === 'narration' && languageMissing" class="text-xs text-warning sm:col-span-2">
                        {{ t('video.voiceLanguageWarning', { languages: options.voice_languages.join(', ') }) }}
                    </p>
                    <div
                        v-if="sound === 'narration' && options.voice_cloning"
                        class="flex flex-col gap-1 sm:col-span-2"
                    >
                        <span class="text-xs font-bold">{{ t('video.voiceSample') }}</span>
                        <div class="grid gap-2 sm:grid-cols-2">
                            <select
                                v-model="voiceSample"
                                class="select select-sm w-full"
                                :aria-label="t('video.voiceSample')"
                                :disabled="Boolean(sampleFile)"
                            >
                                <option value="">
                                    {{ t(sampleFile ? 'video.musicNew' : 'video.voiceSampleNone') }}
                                </option>
                                <option v-for="item in options.samples" :key="item" :value="item">
                                    {{ fileName(item) }}
                                </option>
                            </select>
                            <input
                                type="file"
                                class="file-input file-input-sm w-full"
                                :accept="AUDIO_TYPES"
                                :aria-label="t('video.voiceSampleUpload')"
                                @change="pickFile($event, 'sample')"
                            />
                        </div>
                        <label v-if="sampleFile" class="flex items-start gap-2 text-xs">
                            <input v-model="sampleAllowed" type="checkbox" class="checkbox mt-0.5 checkbox-xs" />
                            {{ t('video.voiceSampleConsent') }}
                        </label>
                        <span class="text-xs text-base-content/70">{{ t('video.voiceSampleHelp') }}</span>
                    </div>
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
                <button v-if="result?.scenes.length" type="button" class="btn btn-ghost" @click="step = 'studio'">
                    {{ t('video.backToStudio') }}
                </button>
                <button type="submit" class="btn btn-primary" :disabled="Boolean(problem)">
                    <i class="bi-stars" aria-hidden="true" />
                    {{ t(result?.scenes.length ? 'video.makeAgain' : 'video.make') }}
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
                    {{ t(`video.stage.${item}`) }}
                    <span v-if="item === stage && item !== 'voice'">{{ Math.round(progress * 100) }}%</span>
                </li>
            </ul>
            <progress
                v-if="stage !== 'voice'"
                class="progress w-full max-w-md progress-primary"
                :value="progress"
                max="1"
            />
            <p class="max-w-md text-center text-xs text-base-content/70">
                {{ t(stage === 'clips' ? 'video.clipsHelp' : 'video.workingHelp') }}
            </p>
        </div>

        <!-- Step 2: the studio, where the video is changed and completed -->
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
                    <p v-if="result.output" class="flex flex-wrap items-center gap-2 text-xs text-base-content/70">
                        <button class="btn btn-xs" @click="download(result.output)">
                            <i class="bi-download" aria-hidden="true" />
                            {{ t('media.download') }}
                        </button>
                        {{ t('video.onAirHelp') }}
                    </p>

                    <dl class="stats stats-horizontal border border-base-content/20 bg-base-100">
                        <div class="stat px-4 py-2">
                            <dt class="stat-title">{{ t('video.cost') }}</dt>
                            <dd class="stat-value text-xl">{{ money(result.cost) }}</dd>
                        </div>
                        <div class="stat px-4 py-2">
                            <dt class="stat-title">{{ t('video.costMonth') }}</dt>
                            <dd class="stat-value text-xl">{{ money(options.cost_month) }}</dd>
                        </div>
                    </dl>
                    <p class="text-xs text-base-content/70">{{ t('video.costHelp') }}</p>

                    <div v-if="voiceOverflow" class="alert alert-soft alert-warning text-sm">
                        <i class="bi-exclamation-triangle" aria-hidden="true" />
                        <span>{{ t('video.voiceTooLong', { seconds: voiceOverflow }) }}</span>
                    </div>

                    <fieldset v-if="sound === 'narration'" class="fieldset">
                        <legend class="fieldset-legend">{{ t('video.narration') }}</legend>
                        <textarea v-model="narration" class="textarea h-24 w-full" maxlength="4000" />
                    </fieldset>
                </div>

                <div class="flex flex-col gap-3">
                    <p class="text-sm text-base-content/70">{{ t('video.reviewHelpAi') }}</p>

                    <ol class="flex flex-col gap-2">
                        <li
                            v-for="(scene, index) in scenes"
                            :key="scene.image"
                            class="flex flex-col gap-2 rounded-box border border-base-content/20 p-2"
                        >
                            <div class="flex items-start gap-2">
                                <span class="badge mt-1 shrink-0 badge-neutral">{{ index + 1 }}</span>
                                <p class="grow text-xs text-base-content/70" :title="scene.prompt">
                                    <i class="bi-film" aria-hidden="true" />
                                    {{ t('video.secondsShort', { seconds: Math.round(scene.seconds * 10) / 10 }) }}
                                    · {{ scene.prompt || t('video.clipNumber', { number: index + 1 }) }}
                                </p>
                                <span class="shrink-0 whitespace-nowrap">
                                    <button
                                        class="btn btn-ghost btn-xs"
                                        :disabled="index === 0"
                                        :title="t('video.moveEarlier')"
                                        :aria-label="`${t('video.moveEarlier')}: ${index + 1}`"
                                        @click="moveScene(index, -1)"
                                    >
                                        <i class="bi-arrow-up" aria-hidden="true" />
                                    </button>
                                    <button
                                        class="btn btn-ghost btn-xs"
                                        :disabled="index === scenes.length - 1"
                                        :title="t('video.moveLater')"
                                        :aria-label="`${t('video.moveLater')}: ${index + 1}`"
                                        @click="moveScene(index, 1)"
                                    >
                                        <i class="bi-arrow-down" aria-hidden="true" />
                                    </button>
                                    <button
                                        class="btn btn-ghost btn-xs"
                                        :class="{ 'btn-active': refilming === index }"
                                        :title="t('video.refilm')"
                                        :aria-label="`${t('video.refilm')}: ${index + 1}`"
                                        @click="openRefilm(index)"
                                    >
                                        <i class="bi-arrow-repeat" aria-hidden="true" />
                                    </button>
                                    <button
                                        class="btn btn-ghost btn-xs"
                                        :disabled="scenes.length <= 1"
                                        :title="t('video.removeScene')"
                                        :aria-label="`${t('video.removeScene')}: ${index + 1}`"
                                        @click="removeScene(index)"
                                    >
                                        <i class="bi-trash" aria-hidden="true" />
                                    </button>
                                </span>
                            </div>
                            <input
                                v-model="scene.text"
                                type="text"
                                class="input input-sm w-full"
                                maxlength="200"
                                :aria-label="t('video.sceneText', { number: index + 1 })"
                                :placeholder="t('video.sceneTextPlaceholder')"
                            />
                            <div v-if="detailsOpen" class="grid grid-cols-2 gap-2">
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
                            <div v-if="refilming === index" class="flex flex-col gap-2 rounded-box bg-base-200 p-2">
                                <textarea
                                    v-model="refilmPrompt"
                                    class="textarea h-20 w-full textarea-sm"
                                    maxlength="1500"
                                    :aria-label="t('video.refilmTitle', { number: index + 1 })"
                                />
                                <div class="flex flex-wrap items-center justify-end gap-2">
                                    <span class="text-xs text-base-content/70">{{ estimate(longestClip) }}</span>
                                    <button
                                        class="btn btn-sm btn-primary"
                                        :disabled="!refilmPrompt.trim() || studioChanged"
                                        @click="filmScene(refilmPrompt, index, true)"
                                    >
                                        <i class="bi-stars" aria-hidden="true" />
                                        {{ t('video.refilm') }}
                                    </button>
                                </div>
                            </div>
                        </li>
                    </ol>

                    <div class="flex flex-wrap items-center justify-between gap-2">
                        <button class="btn btn-ghost btn-xs" @click="detailsOpen = !detailsOpen">
                            <i :class="detailsOpen ? 'bi-chevron-up' : 'bi-sliders'" aria-hidden="true" />
                            {{ t(detailsOpen ? 'video.hideDetails' : 'video.showDetails') }}
                        </button>
                        <button
                            class="btn btn-sm btn-primary"
                            :disabled="!studioChanged && Boolean(result.output)"
                            @click="applyChanges"
                        >
                            <i class="bi-arrow-repeat" aria-hidden="true" />
                            {{ t('video.applyChanges') }}
                        </button>
                    </div>
                    <p v-if="studioChanged" class="text-xs text-warning">{{ t('video.applyFirst') }}</p>

                    <fieldset class="fieldset rounded-box bg-base-200 p-3" :disabled="studioChanged">
                        <legend class="fieldset-legend">{{ t('video.addScene') }}</legend>
                        <textarea
                            v-model="newPrompt"
                            class="textarea h-20 w-full textarea-sm"
                            maxlength="1500"
                            :disabled="!canAddScene"
                            :placeholder="t('video.scenePromptPlaceholder')"
                        />
                        <div class="flex flex-wrap items-center gap-2">
                            <select
                                v-model.number="newPosition"
                                class="select w-auto select-sm"
                                :aria-label="t('video.scenePosition')"
                            >
                                <option :value="-1">{{ t('video.atEnd') }}</option>
                                <option v-for="(scene, index) in scenes" :key="scene.image" :value="index">
                                    {{ t('video.beforeScene', { number: index + 1 }) }}
                                </option>
                            </select>
                            <select
                                v-if="options.clip_seconds.length > 1"
                                v-model.number="newSeconds"
                                class="select w-auto select-sm"
                                :aria-label="t('video.length')"
                            >
                                <option :value="0">
                                    {{ t('video.secondsShort', { seconds: longestClip }) }}
                                </option>
                                <option
                                    v-for="length in options.clip_seconds.filter((item) => item !== longestClip)"
                                    :key="length"
                                    :value="length"
                                >
                                    {{ t('video.secondsShort', { seconds: length }) }}
                                </option>
                            </select>
                            <span class="grow text-xs text-base-content/70">{{ estimate(sceneLength) }}</span>
                            <button
                                class="btn btn-sm btn-primary"
                                :disabled="!newPrompt.trim() || !canAddScene"
                                @click="
                                    filmScene(newPrompt, newPosition < 0 ? undefined : newPosition, false, newSeconds)
                                "
                            >
                                <i class="bi-plus-lg" aria-hidden="true" />
                                {{ t('video.film') }}
                            </button>
                        </div>
                        <p v-if="!canAddScene" class="label whitespace-normal">
                            {{ t('video.tooManyScenes', { max: options.max_scenes }) }}
                        </p>
                    </fieldset>

                    <fieldset
                        v-if="options.script"
                        class="fieldset rounded-box bg-base-200 p-3"
                        :disabled="studioChanged"
                    >
                        <legend class="fieldset-legend">{{ t('video.redoTitle') }}</legend>
                        <div class="flex gap-2">
                            <input
                                v-model="wish"
                                type="text"
                                class="input input-sm grow"
                                maxlength="500"
                                :placeholder="t('video.wishPlaceholder')"
                                @keydown.enter.prevent="wish.trim() && revise()"
                            />
                            <button class="btn btn-sm" :disabled="!wish.trim()" @click="revise">
                                <i class="bi-magic" aria-hidden="true" />
                                {{ t('video.redo') }}
                            </button>
                        </div>
                        <p class="label whitespace-normal">{{ t('video.wishHelp') }}</p>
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
