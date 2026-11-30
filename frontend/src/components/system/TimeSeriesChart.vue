<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useElementSize } from '@vueuse/core'

export interface ChartSeries {
    label: string
    /** One value per entry of `times`; `null` breaks the line. */
    values: (number | null)[]
    /** A CSS color, for example `var(--color-accent)`. */
    color: string
    /** Draws a dashed line, so series differ by more than their color. */
    dashed?: boolean
    /** Fills the area below the line. */
    fill?: boolean
}

const props = withDefaults(
    defineProps<{
        /** `Date.now()` values of the readings, oldest first. */
        times: number[]
        series: ChartSeries[]
        /** Length of the shown time range in seconds, ending now. */
        window: number
        /** Fixed top of the scale; without it the scale follows the data. */
        max?: number
        /** Smallest top of a scale that follows the data. */
        minMax?: number
        format: (value: number) => string
        /** Accessible description of the chart. */
        label: string
        height?: number
        /** Shows the scale on the right side. */
        axis?: boolean
        /** Rounds the scale in steps of 1024, for byte values. */
        binary?: boolean
    }>(),
    { height: 72, minMax: 1, axis: false, max: undefined, binary: false },
)

const chart = ref<HTMLElement>()
const { width } = useElementSize(chart)
const gradientId = useId()

const cursor = ref<number>()

/** A round top for the scale: 1, 2 or 5 times a power of ten above the peak. */
function niceMax(value: number) {
    const target = Math.max(value, props.minMax)
    // Byte values are shown in KiB, MiB and so on; round within that unit.
    const unit = props.binary ? 1024 ** Math.floor(Math.log(target) / Math.log(1024)) : 1
    const scaled = target / unit
    const power = 10 ** Math.floor(Math.log10(scaled))

    for (const step of [1, 2, 5, 10]) {
        if (step * power >= scaled) return step * power * unit
    }

    return target
}

const top = computed(() => {
    if (props.max !== undefined) return props.max

    let peak = 0

    for (const series of props.series) {
        for (const value of series.values) {
            if (value !== null && value > peak) peak = value
        }
    }

    // Leave headroom so the line does not touch the upper edge.
    return niceMax(peak * 1.1)
})

const end = computed(() => props.times.at(-1) ?? Date.now())
const start = computed(() => end.value - props.window * 1000)

function x(time: number) {
    return ((time - start.value) / (props.window * 1000)) * 100
}

function y(value: number) {
    return 100 - (Math.min(value, top.value) / top.value) * 100
}

/** Polylines of each series, split at gaps. */
const paths = computed(() =>
    props.series.map((series) => {
        const lines: string[] = []
        const areas: string[] = []
        let points: [number, number][] = []

        const flush = () => {
            if (points.length > 1) {
                const line = points.map(([px, py], index) => `${index ? 'L' : 'M'}${px.toFixed(2)},${py.toFixed(2)}`)

                lines.push(line.join(''))
                areas.push(`${line.join('')}L${points.at(-1)![0].toFixed(2)},100L${points[0]![0].toFixed(2)},100Z`)
            }

            points = []
        }

        series.values.forEach((value, index) => {
            const time = props.times[index]

            if (value === null || time === undefined || time < start.value) {
                flush()
                return
            }

            points.push([x(time), y(value)])
        })
        flush()

        return { line: lines.join(''), area: areas.join('') }
    }),
)

const grid = [25, 50, 75]

const ticks = computed(() => [top.value, top.value / 2].map((value) => ({ value, y: y(value) })))

function nearest(clientX: number) {
    const element = chart.value

    if (!element || props.times.length === 0) return undefined

    const rect = element.getBoundingClientRect()
    const time = start.value + ((clientX - rect.left) / rect.width) * props.window * 1000
    let best = 0

    props.times.forEach((value, index) => {
        if (Math.abs(value - time) < Math.abs(props.times[best]! - time)) best = index
    })

    return best
}

function onPointer(event: PointerEvent) {
    cursor.value = nearest(event.clientX)
}

function onKey(event: KeyboardEvent) {
    const last = props.times.length - 1

    if (last < 0) return

    if (event.key === 'ArrowLeft') {
        cursor.value = Math.max(0, (cursor.value ?? last + 1) - 1)
    } else if (event.key === 'ArrowRight') {
        cursor.value = Math.min(last, (cursor.value ?? last - 1) + 1)
    } else if (event.key === 'Escape') {
        cursor.value = undefined
        return
    } else {
        return
    }

    event.preventDefault()
}

const tooltip = computed(() => {
    const index = cursor.value
    const time = index === undefined ? undefined : props.times[index]

    if (index === undefined || time === undefined || time < start.value) return undefined

    const left = x(time)

    return {
        left,
        alignRight: left > 60,
        time: new Date(time).toLocaleTimeString(),
        rows: props.series.map((series) => ({
            label: series.label,
            color: series.color,
            dashed: series.dashed,
            value: series.values[index],
            y: series.values[index] == null ? undefined : y(series.values[index]!),
        })),
    }
})
</script>
<template>
    <div class="chart" :class="{ 'has-axis': axis }">
        <div
            ref="chart"
            class="chart-plot"
            :style="{ height: `${height}px` }"
            role="img"
            tabindex="0"
            :aria-label="label"
            @pointermove="onPointer"
            @pointerdown="onPointer"
            @pointerleave="cursor = undefined"
            @blur="cursor = undefined"
            @keydown="onKey"
        >
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" class="chart-svg" aria-hidden="true">
                <defs>
                    <linearGradient
                        v-for="(series, index) in series"
                        :id="`${gradientId}-${index}`"
                        :key="index"
                        x1="0"
                        y1="0"
                        x2="0"
                        y2="1"
                    >
                        <stop offset="0%" :stop-color="series.color" stop-opacity="0.35" />
                        <stop offset="100%" :stop-color="series.color" stop-opacity="0.02" />
                    </linearGradient>
                </defs>

                <line
                    v-for="line in grid"
                    :key="line"
                    x1="0"
                    x2="100"
                    :y1="line"
                    :y2="line"
                    class="chart-grid"
                    vector-effect="non-scaling-stroke"
                />

                <template v-for="(path, index) in paths" :key="index">
                    <path
                        v-if="series[index]?.fill !== false && path.area"
                        :d="path.area"
                        :fill="`url(#${gradientId}-${index})`"
                    />
                    <path
                        v-if="path.line"
                        :d="path.line"
                        fill="none"
                        :stroke="series[index]?.color"
                        stroke-width="1.75"
                        stroke-linejoin="round"
                        stroke-linecap="round"
                        :stroke-dasharray="series[index]?.dashed ? '5 4' : undefined"
                        vector-effect="non-scaling-stroke"
                    />
                </template>

                <line
                    v-if="tooltip"
                    :x1="tooltip.left"
                    :x2="tooltip.left"
                    y1="0"
                    y2="100"
                    class="chart-cursor"
                    vector-effect="non-scaling-stroke"
                />
            </svg>

            <!-- Points are HTML so they stay round on a stretched plot. -->
            <template v-if="tooltip">
                <span
                    v-for="row in tooltip.rows.filter((item) => item.y !== undefined)"
                    :key="row.label"
                    class="chart-dot"
                    :style="{ left: `${tooltip.left}%`, top: `${row.y}%`, background: row.color }"
                />
                <div
                    class="chart-tooltip"
                    :class="{ 'is-right': tooltip.alignRight }"
                    :style="{ left: `${tooltip.left}%` }"
                    role="status"
                >
                    <div class="text-base-content/60">{{ tooltip.time }}</div>
                    <div v-for="row in tooltip.rows" :key="row.label" class="flex items-center gap-2">
                        <span
                            class="chart-key"
                            :class="{ 'is-dashed': row.dashed }"
                            :style="{ borderColor: row.color }"
                            aria-hidden="true"
                        />
                        <span class="grow">{{ row.label }}</span>
                        <span class="font-semibold tabular-nums">{{
                            row.value == null ? '—' : format(row.value)
                        }}</span>
                    </div>
                </div>
            </template>
        </div>

        <div v-if="axis && width > 0" class="chart-axis" :style="{ height: `${height}px` }" aria-hidden="true">
            <span v-for="tick in ticks" :key="tick.value" :style="{ top: `${tick.y}%` }">{{ format(tick.value) }}</span>
            <span style="top: 100%">0</span>
        </div>
    </div>
</template>
<style scoped>
.chart {
    display: flex;
    gap: 0.5rem;
    min-width: 0;
}

.chart-plot {
    position: relative;
    flex: 1 1 auto;
    min-width: 0;
    border-radius: 0.375rem;
    cursor: crosshair;
    touch-action: pan-y;
}

.chart-plot:focus-visible {
    outline: 2px solid var(--color-accent);
    outline-offset: 3px;
}

.chart-svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
}

.chart-grid {
    stroke: color-mix(in oklab, var(--color-base-content) 9%, transparent);
    stroke-width: 1;
}

.chart-cursor {
    stroke: color-mix(in oklab, var(--color-base-content) 45%, transparent);
    stroke-width: 1;
    stroke-dasharray: 3 3;
}

.chart-dot {
    position: absolute;
    width: 8px;
    height: 8px;
    border: 2px solid var(--color-base-100);
    border-radius: 999px;
    transform: translate(-50%, -50%);
    pointer-events: none;
}

.chart-tooltip {
    position: absolute;
    bottom: calc(100% + 6px);
    z-index: 5;
    min-width: 10rem;
    padding: 0.4rem 0.6rem;
    border: 1px solid color-mix(in oklab, var(--color-base-content) 15%, transparent);
    border-radius: 0.5rem;
    background: var(--color-base-100);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.25);
    font-size: 12px;
    white-space: nowrap;
    transform: translateX(-12px);
    pointer-events: none;
}

.chart-tooltip.is-right {
    transform: translateX(calc(-100% + 12px));
}

.chart-key {
    width: 14px;
    border-top: 2px solid;
}

.chart-key.is-dashed {
    border-top-style: dashed;
}

.chart-axis {
    position: relative;
    flex: none;
    width: 4.5rem;
    color: color-mix(in oklab, var(--color-base-content) 55%, transparent);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
}

.chart-axis > span {
    position: absolute;
    left: 0;
    transform: translateY(-50%);
    white-space: nowrap;
}
</style>
