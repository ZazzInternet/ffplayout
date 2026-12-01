<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import {
    graphicSpan,
    moveGraphicEvent,
    resizeGraphicEvent,
    snapTime,
    timelineTicks,
} from '@/composables/graphicsTimeline'
import type { GraphicEvent } from '@/composables/playlistGraphics'

/** One bar per action over the clip length: drag to move, drag the right edge to change the duration. */
const props = defineProps<{
    events: GraphicEvent[]
    /** Clip length in seconds. */
    duration: number
    selected?: number
    /** Indexes of actions with validation errors. */
    invalid?: number[]
    icons: Record<string, string>
}>()
const emit = defineEmits<{
    select: [index: number]
    change: [events: GraphicEvent[], selected: number]
}>()
const { t } = useI18n()
const track = ref<HTMLElement>()
const dragging = ref<{
    pointer: number
    index: number
    x: number
    at: number
    length: number
    mode: 'move' | 'end'
    /** A press only becomes a drag after a few pixels, so selecting a bar never edits it. */
    active: boolean
}>()
const step = computed(() => (props.duration <= 20 ? 0.05 : 0.1))
const ticks = computed(() => timelineTicks(props.duration))
const lastStart = computed(() => Math.max(0, snapTime(props.duration - step.value, step.value)))
const rows = computed(() =>
    props.events.map((event, index) => {
        const span = graphicSpan(event, props.duration)
        const at = Math.max(0, Math.min(props.duration, Number.isFinite(event.at) ? event.at : 0))
        const length = span ? span.end - span.start : 0
        return {
            event,
            index,
            span,
            left: percent(at),
            width: percent(length),
            length,
            // Fades are drawn as ramps on the bar's upper edge.
            shape: span
                ? `polygon(${length ? (span.fadeIn / length) * 100 : 0}% 0, ${
                      length ? 100 - (span.fadeOut / length) * 100 : 100
                  }% 0, 100% 100%, 0 100%)`
                : undefined,
            repeats: span?.repeats.map(([from, to]) => ({ left: percent(from), width: percent(to - from) })) ?? [],
            late: event.at >= props.duration,
        }
    }),
)

function percent(seconds: number) {
    return `${Math.max(0, Math.min(100, (seconds / props.duration) * 100))}%`
}

function seconds(value: number) {
    return `${value.toLocaleString(undefined, { maximumFractionDigits: 2 })} s`
}

function down(event: PointerEvent, index: number, mode: 'move' | 'end') {
    emit('select', index)
    if (event.button !== 0) return
    const row = rows.value[index]
    dragging.value = {
        pointer: event.pointerId,
        index,
        x: event.clientX,
        at: row.event.at,
        length: row.length,
        mode,
        active: false,
    }
    track.value?.setPointerCapture(event.pointerId)
    event.preventDefault()
}

function move(event: PointerEvent) {
    const drag = dragging.value
    const width = track.value?.getBoundingClientRect().width
    if (!drag || drag.pointer !== event.pointerId || !width) return
    if (!drag.active && Math.abs(event.clientX - drag.x) < 3) return
    drag.active = true
    const delta = ((event.clientX - drag.x) * props.duration) / width
    if (drag.mode === 'move') setTime(drag.index, drag.at + delta)
    else setLength(drag.index, drag.length + delta)
}

function endDrag() {
    dragging.value = undefined
}

function setTime(index: number, at: number) {
    const value = Math.max(0, Math.min(lastStart.value, snapTime(at, step.value)))
    if (value === props.events[index].at) return
    const result = moveGraphicEvent(props.events, index, value)
    if (dragging.value?.index === index) dragging.value.index = result.index
    emit('change', result.events, result.index)
}

function setLength(index: number, length: number) {
    const event = props.events[index]
    const room = Math.max(step.value, props.duration - event.at)
    const value = Math.max(step.value, Math.min(snapTime(room, 0.01), snapTime(length, step.value)))
    if (value === event.duration) return
    emit('change', resizeGraphicEvent(props.events, index, value), index)
}

function key(event: KeyboardEvent, index: number, mode: 'move' | 'end') {
    const direction = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[event.key]
    if (!direction) return
    event.preventDefault()
    const amount = direction * (event.shiftKey ? 1 : step.value)
    if (mode === 'move') {
        const moved = Math.max(0, Math.min(lastStart.value, snapTime(props.events[index].at + amount, step.value)))
        const result = moveGraphicEvent(props.events, index, moved)
        emit('change', result.events, result.index)
    } else setLength(index, rows.value[index].length + amount)
}
</script>

<template>
    <div class="mb-3 select-none" role="group" :aria-label="t('graphicsEditor.timeline')">
        <div class="flex items-baseline justify-between gap-2 mb-1">
            <p class="text-sm font-semibold">{{ t('graphicsEditor.timeline') }}</p>
            <p class="text-xs text-base-content/70 tabular-nums">{{ seconds(duration) }}</p>
        </div>
        <div class="flex gap-2">
            <div class="w-9 shrink-0" aria-hidden="true" />
            <div class="relative flex-1 h-4 text-[10px] text-base-content/70 tabular-nums" aria-hidden="true">
                <span
                    v-for="(tick, index) in ticks"
                    :key="tick"
                    class="absolute top-0"
                    :class="index === 0 ? '' : index === ticks.length - 1 ? '-translate-x-full' : '-translate-x-1/2'"
                    :style="{ left: percent(tick) }"
                    >{{ tick.toLocaleString(undefined, { maximumFractionDigits: 1 }) }}</span
                >
            </div>
        </div>
        <div
            ref="track"
            class="touch-none"
            @pointermove="move"
            @pointerup="endDrag"
            @pointercancel="endDrag"
            @lostpointercapture="endDrag"
        >
            <div v-for="row in rows" :key="row.index" class="flex items-center gap-2 mb-1">
                <button
                    type="button"
                    class="btn btn-xs w-9 px-0 shrink-0 tabular-nums"
                    :class="selected === row.index ? 'btn-primary' : 'btn-ghost'"
                    :aria-pressed="selected === row.index"
                    :aria-label="`${row.index + 1}: ${t(`graphicsEditor.actions.${row.event.action}`)}`"
                    :title="t(`graphicsEditor.actions.${row.event.action}`)"
                    @click="emit('select', row.index)"
                >
                    {{ row.index + 1 }}<i :class="icons[row.event.action]" aria-hidden="true" />
                </button>
                <div
                    class="relative flex-1 h-7 rounded-sm bg-base-200 border"
                    :class="
                        invalid?.includes(row.index)
                            ? 'border-error'
                            : selected === row.index
                              ? 'border-primary'
                              : 'border-base-content/20'
                    "
                >
                    <div
                        v-for="(repeat, n) in row.repeats"
                        :key="n"
                        class="absolute inset-y-1 bg-primary/30 pointer-events-none"
                        :style="{ left: repeat.left, width: repeat.width, clipPath: row.shape }"
                        aria-hidden="true"
                    />
                    <template v-if="row.span">
                        <div
                            class="absolute inset-y-1 min-w-1 pointer-events-none"
                            :class="invalid?.includes(row.index) ? 'bg-error' : 'bg-primary'"
                            :style="{ left: row.left, width: row.width, clipPath: row.shape }"
                            aria-hidden="true"
                        />
                        <div
                            role="slider"
                            tabindex="0"
                            class="absolute inset-y-0 min-w-3 cursor-grab active:cursor-grabbing rounded-sm focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-primary"
                            :style="{ left: row.left, width: row.width }"
                            :aria-label="t('graphicsEditor.timelineMove', { index: row.index + 1 })"
                            :aria-valuemin="0"
                            :aria-valuemax="lastStart"
                            :aria-valuenow="row.event.at"
                            :aria-valuetext="seconds(row.event.at)"
                            :title="`${seconds(row.event.at)} → ${seconds(row.span.end)}`"
                            @pointerdown="down($event, row.index, 'move')"
                            @keydown="key($event, row.index, 'move')"
                        />
                        <div
                            role="slider"
                            tabindex="0"
                            class="absolute inset-y-0 w-3 -translate-x-1/2 cursor-ew-resize flex items-center justify-center focus-visible:outline-2 focus-visible:outline-primary"
                            :style="{ left: `calc(${row.left} + ${row.width})` }"
                            :aria-label="t('graphicsEditor.timelineResize', { index: row.index + 1 })"
                            :aria-valuemin="step"
                            :aria-valuemax="Math.max(step, duration - row.event.at)"
                            :aria-valuenow="row.length"
                            :aria-valuetext="seconds(row.length)"
                            :title="t('graphicsEditor.timelineResize', { index: row.index + 1 })"
                            @pointerdown.stop="down($event, row.index, 'end')"
                            @keydown="key($event, row.index, 'end')"
                        >
                            <span
                                class="block w-1 h-4 rounded-full bg-base-content"
                                :class="{ 'opacity-50': row.span.open }"
                                aria-hidden="true"
                            />
                        </div>
                    </template>
                    <div
                        v-else
                        role="slider"
                        tabindex="0"
                        class="absolute inset-y-0 w-6 -translate-x-1/2 cursor-grab active:cursor-grabbing flex items-center justify-center focus-visible:outline-2 focus-visible:outline-primary"
                        :class="
                            invalid?.includes(row.index)
                                ? 'text-error'
                                : row.late
                                  ? 'text-warning'
                                  : 'text-base-content'
                        "
                        :style="{ left: row.left }"
                        :aria-label="t('graphicsEditor.timelineMove', { index: row.index + 1 })"
                        :aria-valuemin="0"
                        :aria-valuemax="lastStart"
                        :aria-valuenow="row.event.at"
                        :aria-valuetext="seconds(row.event.at)"
                        :title="
                            row.late
                                ? t('graphicsEditor.beyondEnd')
                                : `${seconds(row.event.at)} · ${t(`graphicsEditor.actions.${row.event.action}`)}`
                        "
                        @pointerdown="down($event, row.index, 'move')"
                        @keydown="key($event, row.index, 'move')"
                    >
                        <span class="absolute inset-y-0 left-1/2 border-l border-current" aria-hidden="true" />
                        <i :class="icons[row.event.action]" class="relative bg-base-200 text-xs" aria-hidden="true" />
                    </div>
                </div>
            </div>
        </div>
        <p class="text-xs text-base-content/70">{{ t('graphicsEditor.timelineHelp') }}</p>
    </div>
</template>
