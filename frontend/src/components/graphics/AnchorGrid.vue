<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { graphicAligns, type GraphicAlign, type GraphicAnchor } from '@/composables/graphicsLayout'

/** Nine placement presets: corners, edges and centre. */
defineProps<{
    active?: readonly [GraphicAlign | undefined, GraphicAlign | undefined]
    disabled?: boolean
    label?: string
}>()
const emit = defineEmits<{ select: [anchor: GraphicAnchor] }>()
const { t } = useI18n()
const names = { start: ['left', 'top'], center: ['center', 'middle'], end: ['right', 'bottom'] } as const

function name(horizontal: GraphicAlign, vertical: GraphicAlign) {
    return horizontal === 'center' && vertical === 'center' ? 'center' : `${names[vertical][1]}-${names[horizontal][0]}`
}
</script>

<template>
    <div
        class="grid grid-cols-3 gap-0.5 w-fit shrink-0 p-0.5 rounded-sm border border-base-content/30 bg-base-200"
        role="group"
        :aria-label="label ?? t('graphicsCanvas.anchor')"
    >
        <template v-for="vertical in graphicAligns" :key="vertical">
            <button
                v-for="horizontal in graphicAligns"
                :key="horizontal"
                type="button"
                class="btn btn-xs btn-square"
                :class="active?.[0] === horizontal && active?.[1] === vertical ? 'btn-primary' : 'btn-ghost'"
                :aria-pressed="active?.[0] === horizontal && active?.[1] === vertical"
                :aria-label="t(`graphicsCanvas.anchors.${name(horizontal, vertical)}`)"
                :title="t(`graphicsCanvas.anchors.${name(horizontal, vertical)}`)"
                :disabled="disabled"
                @click="emit('select', [horizontal, vertical])"
            >
                <span
                    class="block w-1.5 h-1.5 rounded-full bg-current"
                    :class="{ 'opacity-40': !(active?.[0] === horizontal && active?.[1] === vertical) }"
                    aria-hidden="true"
                />
            </button>
        </template>
    </div>
</template>
