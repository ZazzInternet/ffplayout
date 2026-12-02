<script setup lang="ts">
import { computed, ref } from 'vue'
import { useElementSize } from '@vueuse/core'
import { useI18n } from 'vue-i18n'
import { graphicSafeMargin, type GraphicAnchor } from '@/composables/graphicsLayout'
import {
    formatTextPosition,
    parseTextPosition,
    textAnchorPlacement,
    textPlacementFromBox,
    type TextPlacement,
} from '@/composables/textPosition'
import AnchorGrid from './AnchorGrid.vue'
import SliderField from './SliderField.vue'

/** Text overlay placement: a styled preview that can be dragged, nine anchors and edge distances. */
const x = defineModel<string>('x', { required: true })
const y = defineModel<string>('y', { required: true })
const props = defineProps<{ preset: TextPreset; canvas: [number, number] }>()
const { t } = useI18n()
const surface = ref<HTMLElement>()
const box = ref<HTMLElement>()
const { width: previewWidth } = useElementSize(surface)
const guides = ref<[boolean, boolean]>([false, false])
const dragging = ref<{ pointer: number; x: number; y: number; left: number; top: number }>()
const placement = computed<[TextPlacement, TextPlacement]>(() => [
    parseTextPosition(x.value),
    parseTextPosition(y.value),
])
const anchor = computed(() => [placement.value[0].align, placement.value[1].align] as GraphicAnchor)
const scale = computed(() => (props.canvas[0] > 0 ? previewWidth.value / props.canvas[0] : 0))
const scrolling = computed(() => props.preset.scroll_direction !== 'none')
const sample = computed(() =>
    props.preset.use_filename ? t('message.previewFilename') : props.preset.text.trim() || t('message.previewSample'),
)

function rgba(hex: string, alpha: number, fallback: string) {
    const value = /^#?([0-9a-f]{6})$/i.exec(hex.trim())?.[1] ?? fallback
    const channels = [0, 2, 4].map((start) => parseInt(value.slice(start, start + 2), 16))
    return `rgba(${channels.join(', ')}, ${Math.max(0, Math.min(1, Number(alpha) || 0))})`
}

const boxStyle = computed(() => {
    const [horizontal, vertical] = placement.value
    const pixels = (value: number) => `${value * scale.value}px`
    const fontSize = Math.max(0, Number(props.preset.font_size) || 0)
    const padding = props.preset.background_enabled ? Math.max(0, Number(props.preset.background_padding) || 0) : 0
    return {
        left: horizontal.align === 'start' ? pixels(horizontal.offset) : horizontal.align === 'center' ? '50%' : 'auto',
        right: horizontal.align === 'end' ? pixels(horizontal.offset) : 'auto',
        top: vertical.align === 'start' ? pixels(vertical.offset) : vertical.align === 'center' ? '50%' : 'auto',
        bottom: vertical.align === 'end' ? pixels(vertical.offset) : 'auto',
        transform: `translate(${horizontal.align === 'center' ? '-50%' : '0'}, ${
            vertical.align === 'center' ? '-50%' : '0'
        })`,
        fontFamily: `'${props.preset.font_family.replace(/['\\]/g, '')}', sans-serif`,
        fontWeight: { normal: 400, semibold: 600, bold: 700 }[props.preset.font_weight] ?? 400,
        fontSize: pixels(fontSize),
        lineHeight: pixels(fontSize * 1.2 + (Number(props.preset.line_spacing) || 0)),
        color: rgba(props.preset.text_color, props.preset.text_opacity, 'ffffff'),
        background: props.preset.background_enabled
            ? rgba(props.preset.background_color, props.preset.background_opacity, '000000')
            : 'transparent',
        padding: pixels(padding),
        opacity: Math.max(0, Math.min(1, Number(props.preset.opacity) || 0)),
    }
})

function place(target: GraphicAnchor) {
    const margin = graphicSafeMargin(props.canvas)
    x.value = formatTextPosition(textAnchorPlacement(target[0], placement.value[0], props.canvas[0], margin))
    y.value = formatTextPosition(textAnchorPlacement(target[1], placement.value[1], props.canvas[1], margin))
}

function offset(axis: 0 | 1, value: number) {
    const model = axis ? y : x
    model.value = formatTextPosition({ ...placement.value[axis], offset: value })
}

/** Current box position inside the preview, in preview pixels. */
function measure() {
    const outer = surface.value?.getBoundingClientRect()
    const inner = box.value?.getBoundingClientRect()
    if (!outer?.width || !outer.height || !inner) return undefined
    return { outer, inner, left: inner.left - outer.left, top: inner.top - outer.top }
}

function moveTo(left: number, top: number, snap: boolean) {
    const current = measure()
    if (!current) return
    const next = [
        textPlacementFromBox(left, current.inner.width, current.outer.width, props.canvas[0], snap),
        textPlacementFromBox(top, current.inner.height, current.outer.height, props.canvas[1], snap),
    ]
    guides.value = snap ? [next[0].align === 'center', next[1].align === 'center'] : [false, false]
    x.value = formatTextPosition(next[0])
    y.value = formatTextPosition(next[1])
}

function down(event: PointerEvent) {
    const current = measure()
    if (event.button !== 0 || !current) return
    dragging.value = {
        pointer: event.pointerId,
        x: event.clientX,
        y: event.clientY,
        left: current.left,
        top: current.top,
    }
    surface.value?.setPointerCapture(event.pointerId)
    event.preventDefault()
}

function move(event: PointerEvent) {
    const drag = dragging.value
    if (!drag || drag.pointer !== event.pointerId) return
    moveTo(drag.left + event.clientX - drag.x, drag.top + event.clientY - drag.y, true)
}

function endDrag() {
    dragging.value = undefined
    guides.value = [false, false]
}

function key(event: KeyboardEvent) {
    const direction = (
        { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<
            string,
            [number, number]
        >
    )[event.key]
    const current = measure()
    if (!direction || !current || !scale.value) return
    event.preventDefault()
    // Steps are program pixels (2 px; Shift: 10 px), without centre snapping.
    const step = (event.shiftKey ? 10 : 2) * scale.value
    moveTo(current.left + direction[0] * step, current.top + direction[1] * step, false)
}
</script>

<template>
    <div class="min-w-0">
        <div class="flex flex-wrap items-center justify-between gap-2 mb-1">
            <p class="text-sm font-semibold">{{ t('message.preview') }} · {{ canvas[0] }} × {{ canvas[1] }}</p>
            <p class="text-xs tabular-nums text-base-content/70" role="status">X {{ x }} · Y {{ y }}</p>
        </div>
        <div
            ref="surface"
            class="relative overflow-hidden bg-base-300 border border-base-content/30 rounded-sm touch-none"
            :style="{
                aspectRatio: `${canvas[0]} / ${canvas[1]}`,
                backgroundImage:
                    'conic-gradient(color-mix(in srgb, currentColor 8%, transparent) 25%, transparent 0 50%, color-mix(in srgb, currentColor 8%, transparent) 0 75%, transparent 0)',
                backgroundSize: '20px 20px',
            }"
            @pointermove="move"
            @pointerup="endDrag"
            @pointercancel="endDrag"
            @lostpointercapture="endDrag"
        >
            <button
                ref="box"
                type="button"
                class="absolute whitespace-pre text-start cursor-move outline-1 outline-dashed outline-info focus-visible:outline-2"
                :style="boxStyle"
                :aria-label="t('message.moveText')"
                @pointerdown="down"
                @keydown="key"
            >
                {{ sample }}
            </button>
            <div
                v-if="guides[0]"
                class="absolute inset-y-0 left-1/2 border-l border-info pointer-events-none"
                aria-hidden="true"
            />
            <div
                v-if="guides[1]"
                class="absolute inset-x-0 top-1/2 border-t border-info pointer-events-none"
                aria-hidden="true"
            />
        </div>
        <div class="flex flex-wrap items-start gap-3 mt-2">
            <AnchorGrid :active="anchor" :label="t('message.anchor')" @select="place" />
            <div class="flex-1 min-w-40">
                <SliderField
                    :model-value="placement[0].offset"
                    :label="t(placement[0].align === 'end' ? 'message.distanceRight' : 'message.distanceLeft')"
                    :min="0"
                    :max="Math.max(2, Math.floor(canvas[0] / 2))"
                    :hard-max="null"
                    :step="2"
                    unit="px"
                    :disabled="placement[0].align === 'center' || scrolling"
                    @update:model-value="offset(0, $event)"
                />
                <SliderField
                    :model-value="placement[1].offset"
                    :label="t(placement[1].align === 'end' ? 'message.distanceBottom' : 'message.distanceTop')"
                    :min="0"
                    :max="Math.max(2, Math.floor(canvas[1] / 2))"
                    :hard-max="null"
                    :step="2"
                    unit="px"
                    :disabled="placement[1].align === 'center'"
                    @update:model-value="offset(1, $event)"
                />
            </div>
        </div>
        <p class="text-xs text-base-content/70 mt-1">{{ t('message.previewHelp') }}</p>
        <p v-if="scrolling" class="text-xs text-warning">{{ t('message.scrollHint') }}</p>
    </div>
</template>
