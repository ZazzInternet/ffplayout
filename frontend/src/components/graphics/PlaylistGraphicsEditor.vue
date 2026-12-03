<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useGraphicMetadata } from '@/composables/graphicMetadata'
import GraphicSourceInfo from './GraphicSourceInfo.vue'
import { useI18n } from 'vue-i18n'
import GraphicPositionEditor from '@/components/graphics/GraphicPositionEditor.vue'
import EventTimeline from './EventTimeline.vue'
import RepeatField from './RepeatField.vue'
import SegmentedField from './SegmentedField.vue'
import SliderField from './SliderField.vue'
import StepperField from './StepperField.vue'
import { graphicLayerSource, moveGraphicEvent } from '@/composables/graphicsTimeline'
import { useConfig } from '@/stores/config'
import FileBrowserModal from '@/components/utils/FileBrowserModal.vue'
import type { BrowserLoader } from '@/composables/fileBrowser'
import { graphicActions, newGraphicEvent, type GraphicAction, type GraphicEvent } from '@/composables/playlistGraphics'
import { usePlaylistGraphicsValidation } from '@/composables/playlistGraphicsValidation'

const model = defineModel<unknown>()
const props = defineProps<{
    duration: number
    channel: number
    load: BrowserLoader
    manual?: boolean
    embedded?: boolean
    fixedLayer?: boolean
    canvasOverride?: [number, number]
}>()
const emit = defineEmits<{ validity: [valid: boolean] }>()
const { t } = useI18n()
const configStore = useConfig()
const canvas = computed<[number, number]>(
    () =>
        props.canvasOverride ?? [
            configStore.playoutSaved.program?.width ?? configStore.playoutSaved.output.width,
            configStore.playoutSaved.program?.height ?? configStore.playoutSaved.output.height,
        ],
)
const { modified, events, issues, canSave } = usePlaylistGraphicsValidation(
    () => model.value,
    () => props.duration,
)
const selected = ref<number | undefined>(0)
const browsing = ref<number>()
const beyondEnd = computed(() => events.value?.some((event) => event.at >= props.duration))
const actionIcons: Record<GraphicAction, string> = {
    take: 'bi-play-fill',
    update: 'bi-sliders',
    stop: 'bi-stop-fill',
    visibility: 'bi-eye',
    clear: 'bi-eraser',
    clear_all: 'bi-x-octagon',
}
const actionOptions = computed(() =>
    graphicActions.map((value) => ({
        value,
        label: t(`graphicsEditor.actions.${value}`),
        icon: actionIcons[value],
    })),
)
const sourceEndOptions = computed(() => [
    { value: 'hide' as const, label: t('graphicsEditor.hide'), icon: 'bi-eye-slash' },
    { value: 'hold_last' as const, label: t('graphicsEditor.holdLast'), icon: 'bi-pause-fill' },
])
// Sliders cover the usual range; the numeric field beside them accepts any valid value.
const timeMax = computed(() =>
    props.manual || !Number.isFinite(props.duration) || props.duration <= 0 ? 60 : Math.max(1, props.duration),
)
const fadeMax = computed(() => Math.min(10, timeMax.value))
const showTimeline = computed(
    () => !props.manual && !!events.value?.length && Number.isFinite(props.duration) && props.duration > 0,
)
const invalidRows = computed(() => issues.value.map((issue) => issue.index))
const extensions = ['png', 'gif', 'avif', 'mov', 'qt', 'mp4', 'm4v', 'mkv', 'webm', 'avi', 'ts', 'm2ts', 'mts']

/** The graphic an action refers to: its own file, or the one a layer update repositions. */
const reference = computed(() => {
    const index = selected.value
    const event = index === undefined ? undefined : events.value?.[index]
    if (event?.action === 'take') return event
    return event?.action === 'update' ? graphicLayerSource(events.value!, index!) : undefined
})
const sourcePath = computed(() => reference.value?.source?.trim() || undefined)
const sourceSize = computed<[number, number] | undefined>(() =>
    mediaInfo.value?.width && mediaInfo.value?.height ? [mediaInfo.value.width, mediaInfo.value.height] : undefined,
)
const mediaInfo = useGraphicMetadata(
    () => props.channel,
    () => sourcePath.value,
)

/**
 * A size of its own starts at the size of the source, which is what the
 * graphic has without one; even values between 2 and 8192, as the engine needs.
 */
function defaultSize(): [number, number] {
    const [width, height] = sourceSize.value ?? canvas.value
    const even = (value: number) => Math.min(8192, Math.max(2, Math.round(value / 2) * 2))

    return [even(width), even(height)]
}

/** Only videos and animated images have frames of their own to repeat. */
const staticSource = computed(() => mediaInfo.value != null && mediaInfo.value.source_duration == null)

watch(canSave, (valid) => emit('validity', valid), { immediate: true, flush: 'sync' })

function publish(value: GraphicEvent[]) {
    modified.value = true
    model.value = value
}

function update(index: number, patch: Partial<GraphicEvent>) {
    const next = events.value!.slice()
    next[index] = { ...next[index], ...patch }
    if ('duration' in patch) delete next[index].hold
    publish(next)
}

function optional(index: number, key: string, enabled: boolean, value: unknown) {
    const next = events.value!.map((event) => ({ ...event }))
    if (key === 'duration') delete next[index].hold
    if (enabled) next[index][key] = value
    else delete next[index][key]
    publish(next)
}

function totalDuration(event: GraphicEvent) {
    return (
        event.duration ?? (event.hold == null ? undefined : (event.fade_in ?? 0) + event.hold + (event.fade_out ?? 0))
    )
}

function number(event: Event): number {
    return (event.target as HTMLInputElement).valueAsNumber
}

/** Changing a time keeps the list ordered, as validation requires. */
function setAt(index: number, at: number) {
    const moved = moveGraphicEvent(events.value!, index, at)
    timeline(moved.events, moved.index)
}

function timeline(next: GraphicEvent[], index: number) {
    browsing.value = undefined
    publish(next)
    selected.value = index
}

function text(event: Event): string {
    return (event.target as HTMLInputElement).value
}

function checked(event: Event): boolean {
    return (event.target as HTMLInputElement).checked
}

function pair(index: number, key: 'size' | 'position', axis: number, value: number) {
    const tuple = [...(events.value![index][key] ?? [0, 0])] as [number, number]
    tuple[axis] = value
    update(index, { [key]: tuple })
}

function add() {
    const rows = events.value ?? []
    const layer = Math.max(0, ...rows.map((event) => event.layer ?? 0)) + 1
    publish([...rows, newGraphicEvent('take', rows.at(-1)?.at ?? 0, layer)])
    selected.value = rows.length
}

function remove(index: number) {
    if (!window.confirm(t('graphicsEditor.removeQuestion', { index: index + 1 }))) return
    browsing.value = undefined
    publish(events.value!.filter((_, i) => i !== index))
    selected.value = undefined
}

function move(index: number, offset: number) {
    const rows = events.value!.slice()
    ;[rows[index], rows[index + offset]] = [rows[index + offset], rows[index]]
    browsing.value = undefined
    publish(rows)
    selected.value = index + offset
}

function sort() {
    browsing.value = undefined
    publish(events.value!.slice().sort((a, b) => a.at - b.at))
    selected.value = undefined
}

/** Values that "show" and "update" share are kept when the action changes. */
const SHARED_LAYOUT = ['position', 'opacity', 'z_index', 'fade_in', 'fade_out'] as const

function action(index: number, value: GraphicAction) {
    const rows = events.value!.slice()
    const previous = rows[index]
    const next = newGraphicEvent(value, previous.at, previous.layer ?? 1)

    if ((value === 'take' || value === 'update') && (previous.action === 'take' || previous.action === 'update')) {
        for (const key of SHARED_LAYOUT) {
            if (previous[key] != null) Object.assign(next, { [key]: previous[key] })
        }
    }

    rows[index] = next
    publish(rows)
}

function clearAll() {
    if (window.confirm(t('graphicsEditor.clearQuestion'))) publish([])
}

function source(path: string) {
    if (browsing.value !== undefined) update(browsing.value, { source: path })
}
</script>

<template>
    <section :class="embedded ? 'pt-3' : 'mt-4 border-t border-base-content/30 pt-3'">
        <div v-if="!embedded" class="flex items-center justify-between gap-2">
            <h4 class="font-bold">
                {{ t('graphicsEditor.title') }}
                <span class="badge badge-sm">{{ t('graphicsEditor.experimental') }}</span>
            </h4>
            <span v-if="events && !manual" class="text-sm">{{ events.length }}/256</span>
        </div>
        <p v-if="!embedded" class="text-sm text-base-content/70 my-2">
            {{ t(manual ? 'graphicsPage.manualHelp' : 'graphicsEditor.help') }}
        </p>
        <p v-if="events === undefined" role="alert" class="text-warning text-sm">
            {{ t('graphicsEditor.unsupported') }}
        </p>
        <p v-if="beyondEnd" role="status" class="text-warning text-sm mb-2">{{ t('graphicsEditor.beyondEnd') }}</p>
        <ul v-if="issues.length" role="alert" class="text-error text-sm mb-2">
            <li v-for="(issue, index) in issues" :key="index">
                {{ issue.index >= 0 ? `${issue.index + 1}: ` : '' }}{{ t(`graphicsEditor.errors.${issue.code}`) }}
            </li>
        </ul>
        <p v-if="!manual && !modified && canSave && (issues.length || events === undefined)" class="text-sm my-2">
            {{ t('graphicsEditor.preserve') }}
        </p>
        <EventTimeline
            v-if="showTimeline"
            :events="events!"
            :duration="duration"
            :selected="selected"
            :invalid="invalidRows"
            :icons="actionIcons"
            @select="selected = $event"
            @change="timeline"
        />
        <div v-for="(event, index) in events" :key="index" class="border border-base-content/30 rounded-sm mb-2">
            <div v-if="!embedded" class="flex items-center gap-1 bg-base-200 p-2">
                <button
                    type="button"
                    class="text-start flex-1 min-w-0 text-sm font-semibold"
                    :aria-expanded="selected === index"
                    @click="selected = selected === index ? undefined : index"
                >
                    <i :class="selected === index ? 'bi-chevron-down' : 'bi-chevron-right'" aria-hidden="true" />
                    {{ index + 1 }} · {{ event.at }} s · <i :class="actionIcons[event.action]" aria-hidden="true" />
                    {{ t(`graphicsEditor.actions.${event.action}`) }}
                    <span v-if="event.layer !== undefined"> · {{ t('graphicsEditor.layer') }} {{ event.layer }}</span>
                </button>
                <button
                    type="button"
                    class="btn btn-xs btn-square"
                    v-if="!manual"
                    :disabled="index === 0"
                    :aria-label="t('graphicsEditor.up')"
                    :title="t('graphicsEditor.up')"
                    @click="move(index, -1)"
                >
                    <i class="bi-arrow-up" aria-hidden="true" />
                </button>
                <button
                    type="button"
                    class="btn btn-xs btn-square"
                    v-if="!manual"
                    :disabled="index === events!.length - 1"
                    :aria-label="t('graphicsEditor.down')"
                    :title="t('graphicsEditor.down')"
                    @click="move(index, 1)"
                >
                    <i class="bi-arrow-down" aria-hidden="true" />
                </button>
                <button
                    type="button"
                    class="btn btn-xs btn-square"
                    v-if="!manual"
                    :aria-label="t('graphicsEditor.remove')"
                    :title="t('graphicsEditor.remove')"
                    @click="remove(index)"
                >
                    <i class="bi-trash" aria-hidden="true" />
                </button>
            </div>
            <div v-if="embedded || selected === index" class="p-3 grid grid-cols-1 sm:grid-cols-2 gap-3">
                <SegmentedField
                    v-if="!manual"
                    class="sm:col-span-2"
                    :model-value="event.action"
                    :label="t('graphicsEditor.action')"
                    :options="actionOptions"
                    @update:model-value="action(index, $event)"
                />
                <SliderField
                    v-if="!manual"
                    class="sm:col-span-2"
                    :model-value="event.at"
                    :label="t('graphicsEditor.at')"
                    :min="0"
                    :max="timeMax"
                    :hard-max="null"
                    :step="0.1"
                    unit="s"
                    @update:model-value="setAt(index, $event)"
                />
                <StepperField
                    v-if="event.action !== 'clear_all'"
                    :model-value="event.layer ?? 0"
                    :label="t('graphicsEditor.layer')"
                    :min="0"
                    :max="Number.MAX_SAFE_INTEGER"
                    :disabled="fixedLayer"
                    @update:model-value="update(index, { layer: $event })"
                />
                <label v-if="event.action === 'visibility'" class="flex items-center gap-2 self-end pb-1"
                    ><input
                        type="checkbox"
                        class="toggle toggle-sm toggle-primary"
                        :checked="event.visible"
                        @change="update(index, { visible: checked($event) })"
                    /><i :class="event.visible ? 'bi-eye' : 'bi-eye-slash'" aria-hidden="true" />{{
                        t('graphicsEditor.visible')
                    }}</label
                >
                <label v-if="event.action === 'take'" class="fieldset sm:col-span-2">
                    <span>{{ t('graphicsEditor.source') }}</span>
                    <span class="join w-full"
                        ><input
                            :value="event.source"
                            type="text"
                            class="input input-sm join-item min-w-0 w-full"
                            @input="update(index, { source: text($event) })"
                        /><button
                            type="button"
                            class="btn btn-sm btn-primary join-item"
                            :aria-label="t('fileBrowser.title')"
                            @click="browsing = index"
                        >
                            <i class="bi-folder2-open" aria-hidden="true" />{{ t('graphicsEditor.browse') }}
                        </button></span
                    >
                    <GraphicSourceInfo :info="mediaInfo" />
                </label>
                <label v-if="event.action === 'update'" class="flex gap-2 items-center sm:col-span-2"
                    ><input
                        type="checkbox"
                        class="toggle toggle-sm"
                        :checked="event.position != null"
                        @change="optional(index, 'position', checked($event), [0, 0])"
                    />{{ t('graphicsEditor.changePosition') }}</label
                >
                <GraphicPositionEditor
                    v-if="event.action === 'take' && event.source && canvas[0] > 0 && canvas[1] > 0"
                    :channel="channel"
                    :source="event.source"
                    :canvas="canvas"
                    :position="event.position ?? [0, 0]"
                    :size="event.size ?? undefined"
                    :source-size="sourceSize"
                    :opacity="event.opacity ?? undefined"
                    @layout="update(index, $event)"
                />
                <GraphicPositionEditor
                    v-else-if="
                        event.action === 'update' &&
                        event.position != null &&
                        selected === index &&
                        reference?.source &&
                        canvas[0] > 0 &&
                        canvas[1] > 0
                    "
                    :channel="channel"
                    :source="reference.source"
                    :canvas="canvas"
                    :position="event.position"
                    :size="reference.size ?? undefined"
                    :source-size="sourceSize"
                    :opacity="event.opacity ?? reference.opacity ?? undefined"
                    :resizable="false"
                    @layout="$event.position && update(index, { position: $event.position })"
                />
                <template v-if="event.action === 'take' || event.action === 'update'">
                    <label v-if="event.action === 'update'" class="flex gap-2 items-center sm:col-span-2"
                        ><input
                            type="checkbox"
                            class="toggle toggle-sm"
                            :checked="event.opacity != null"
                            @change="optional(index, 'opacity', checked($event), 1)"
                        />{{ t('graphicsEditor.changeOpacity') }}</label
                    >
                    <SliderField
                        v-if="event.action === 'take' || event.opacity != null"
                        class="sm:col-span-2"
                        :model-value="event.opacity ?? 1"
                        :label="t('graphicsEditor.opacityPercent')"
                        percent
                        @update:model-value="update(index, { opacity: $event })"
                    />
                </template>
                <template v-if="event.action === 'take'">
                    <SliderField
                        class="sm:col-span-2"
                        :model-value="event.fade_in ?? 0"
                        :label="t('graphicsEditor.fade_in')"
                        :max="fadeMax"
                        :hard-max="null"
                        :step="0.1"
                        unit="s"
                        @update:model-value="update(index, { fade_in: $event })"
                    />
                    <div class="fieldset sm:col-span-2">
                        <label class="flex items-center gap-2"
                            ><input
                                type="checkbox"
                                class="toggle toggle-sm"
                                :checked="totalDuration(event) != null"
                                @change="optional(index, 'duration', checked($event), Math.min(4, timeMax))"
                            />{{ t('graphicsEditor.duration') }}</label
                        >
                        <SliderField
                            v-if="totalDuration(event) != null"
                            :model-value="totalDuration(event)!"
                            :label="t('graphicsEditor.duration')"
                            hide-label
                            :max="timeMax"
                            :hard-max="null"
                            :step="0.1"
                            unit="s"
                            @update:model-value="update(index, { duration: $event })"
                        />
                        <span v-else class="text-xs text-base-content/70">{{
                            t(manual ? 'graphicsPage.untilStop' : 'graphicsEditor.untilStop')
                        }}</span>
                    </div>
                    <SliderField
                        class="sm:col-span-2"
                        :model-value="event.fade_out ?? 0"
                        :label="t('graphicsEditor.fade_out')"
                        :max="fadeMax"
                        :hard-max="null"
                        :step="0.1"
                        unit="s"
                        @update:model-value="update(index, { fade_out: $event })"
                    />
                    <!-- A cycle is fade in, duration and fade out; without a duration there is nothing to repeat. -->
                    <fieldset
                        class="sm:col-span-2"
                        :disabled="totalDuration(event) == null && (event.repeat ?? 1) === 1"
                    >
                        <RepeatField
                            :model-value="event.repeat ?? 1"
                            :label="t('graphicsEditor.repeat')"
                            @update:model-value="update(index, { repeat: $event })"
                        />
                        <p v-if="totalDuration(event) == null" class="text-xs text-base-content/70">
                            {{ t('graphicsEditor.repeatNeedsDuration') }}
                        </p>
                    </fieldset>
                    <SliderField
                        v-if="(event.repeat ?? 1) !== 1 || (event.pause ?? 0) > 0"
                        class="sm:col-span-2"
                        :model-value="event.pause ?? 0"
                        :label="t('graphicsEditor.pause')"
                        :max="60"
                        :hard-max="null"
                        :step="0.1"
                        unit="s"
                        @update:model-value="update(index, { pause: $event })"
                    />
                </template>
                <details
                    v-if="event.action === 'take' || event.action === 'update'"
                    class="sm:col-span-2 border-t border-base-content/20 pt-2"
                >
                    <summary class="cursor-pointer text-sm font-semibold">
                        <i class="bi-gear" aria-hidden="true" /> {{ t('graphicsEditor.advanced') }}
                    </summary>
                    <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 mt-2">
                        <div v-if="event.action === 'take' || event.position != null" class="fieldset sm:col-span-2">
                            <span>{{ t('graphicsEditor.position') }}</span>
                            <div class="grid grid-cols-2 gap-2">
                                <label v-for="axis in [0, 1]" :key="axis" class="fieldset"
                                    ><span>{{ axis ? 'Y' : 'X' }} (px)</span
                                    ><input
                                        :value="event.position?.[axis] ?? 0"
                                        type="number"
                                        step="1"
                                        class="input input-sm w-full"
                                        @input="pair(index, 'position', axis, number($event))"
                                /></label>
                            </div>
                        </div>
                        <div v-if="event.action === 'take'" class="fieldset sm:col-span-2">
                            <label class="flex items-center gap-2"
                                ><input
                                    type="checkbox"
                                    class="toggle toggle-sm"
                                    :checked="event.size != null"
                                    @change="optional(index, 'size', checked($event), defaultSize())"
                                />{{ t('graphicsEditor.size') }}</label
                            >
                            <span v-if="!event.size && sourceSize" class="text-xs text-base-content/70">
                                {{
                                    t('graphicsEditor.sizeFromSource', { width: sourceSize[0], height: sourceSize[1] })
                                }}
                            </span>
                            <div v-if="event.size" class="grid grid-cols-2 gap-2">
                                <label v-for="axis in [0, 1]" :key="axis" class="fieldset"
                                    ><span>{{ t(axis ? 'graphicsEditor.height' : 'graphicsEditor.width') }}</span
                                    ><input
                                        :value="event.size[axis]"
                                        type="number"
                                        min="2"
                                        max="8192"
                                        step="2"
                                        class="input input-sm w-full"
                                        @input="pair(index, 'size', axis, number($event))"
                                /></label>
                            </div>
                        </div>
                        <div class="fieldset">
                            <label v-if="event.action === 'update'" class="flex gap-2 items-center"
                                ><input
                                    type="checkbox"
                                    class="toggle toggle-sm"
                                    :checked="event.z_index != null"
                                    @change="optional(index, 'z_index', checked($event), 0)"
                                />{{ t('graphicsEditor.z_index') }}</label
                            >
                            <StepperField
                                v-if="event.action === 'take' || event.z_index != null"
                                :model-value="event.z_index ?? 0"
                                :label="t('graphicsEditor.z_index')"
                                :hide-label="event.action === 'update'"
                                :min="-2147483648"
                                :max="2147483647"
                                @update:model-value="update(index, { z_index: $event })"
                            />
                        </div>
                        <template v-if="event.action === 'take'">
                            <p v-if="staticSource" class="text-xs text-base-content/70 sm:col-span-2">
                                {{ t('graphicsEditor.staticSource') }}
                            </p>
                            <template v-else>
                                <RepeatField
                                    :model-value="event.source_repeat ?? 'forever'"
                                    :label="t('graphicsEditor.source_repeat')"
                                    @update:model-value="update(index, { source_repeat: $event })"
                                />
                                <SegmentedField
                                    class="sm:col-span-2"
                                    :model-value="event.source_end ?? 'hide'"
                                    :label="t('graphicsEditor.source_end')"
                                    :options="sourceEndOptions"
                                    @update:model-value="update(index, { source_end: $event })"
                                />
                            </template>
                            <div class="fieldset sm:col-span-2">
                                <label class="flex gap-2 items-center">
                                    <input
                                        type="checkbox"
                                        class="toggle toggle-sm"
                                        :checked="event.high_quality !== false"
                                        @change="update(index, { high_quality: checked($event) })"
                                    />
                                    {{ t('graphicsPage.highQuality') }}
                                </label>
                                <p class="text-xs">{{ t('graphicsPage.qualityHelp') }}</p>
                            </div>
                            <p class="text-xs text-base-content/70 sm:col-span-2">
                                {{ t(manual ? 'graphicsPage.repeatHelp' : 'graphicsEditor.repeatHelp') }}
                            </p>
                        </template>
                    </div>
                </details>
            </div>
        </div>
        <div class="flex flex-wrap gap-2 my-2">
            <button
                v-if="events && !manual"
                type="button"
                class="btn btn-sm"
                :disabled="events.length >= 256"
                @click="add"
            >
                <i class="bi-plus-lg" aria-hidden="true" />{{ t('graphicsEditor.add') }}
            </button>
            <button v-if="!manual && events && events.length > 1" type="button" class="btn btn-sm" @click="sort">
                <i class="bi-sort-numeric-down" aria-hidden="true" />{{ t('graphicsEditor.sort') }}
            </button>
            <button
                v-if="!manual && model != null"
                type="button"
                class="btn btn-sm btn-ghost text-error"
                @click="clearAll"
            >
                <i class="bi-trash" aria-hidden="true" />{{ t('graphicsEditor.clear') }}
            </button>
        </div>
        <details v-if="model != null" class="text-sm mt-2">
            <summary class="cursor-pointer">{{ t('graphicsEditor.advancedJson') }}</summary>
            <pre class="overflow-auto max-h-60 bg-base-200 rounded p-2 mt-2 text-xs">{{
                JSON.stringify(model, null, 2)
            }}</pre>
        </details>
        <FileBrowserModal
            :show="browsing !== undefined"
            :initial-path="browsing === undefined ? '' : (events?.[browsing]?.source ?? '')"
            path-format="relative"
            :extensions="extensions"
            :load="load"
            @select="source"
            @close="browsing = undefined"
        />
    </section>
</template>
