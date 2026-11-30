<script setup lang="ts">
import { computed } from 'vue'

const props = withDefaults(
    defineProps<{
        /** Used share in percent. */
        value: number
        label: string
        size?: number
    }>(),
    { size: 88 },
)

const RADIUS = 40
const CIRCUMFERENCE = 2 * Math.PI * RADIUS

const clamped = computed(() => Math.min(100, Math.max(0, props.value)))
const dash = computed(() => `${(clamped.value / 100) * CIRCUMFERENCE} ${CIRCUMFERENCE}`)
const level = computed(() => {
    if (clamped.value >= 90) return 'is-critical'
    if (clamped.value >= 75) return 'is-high'

    return ''
})
</script>
<template>
    <div
        class="usage-ring"
        :class="level"
        :style="{ width: `${size}px`, height: `${size}px` }"
        role="meter"
        :aria-label="label"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="Math.round(clamped)"
    >
        <svg viewBox="0 0 100 100" aria-hidden="true">
            <circle cx="50" cy="50" :r="RADIUS" class="ring-track" />
            <circle cx="50" cy="50" :r="RADIUS" class="ring-value" :stroke-dasharray="dash" />
        </svg>
        <span class="ring-text">{{ Math.round(clamped) }}%</span>
    </div>
</template>
<style scoped>
.usage-ring {
    --ring-color: var(--color-success);
    position: relative;
    flex: none;
}

.usage-ring.is-high {
    --ring-color: var(--color-warning);
}

.usage-ring.is-critical {
    --ring-color: var(--color-error);
}

.usage-ring svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
}

.usage-ring circle {
    fill: none;
    stroke-width: 9;
}

.ring-track {
    stroke: color-mix(in oklab, var(--color-base-content) 12%, transparent);
}

.ring-value {
    stroke: var(--ring-color);
    stroke-linecap: round;
    transition: stroke-dasharray 600ms ease;
}

.ring-text {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 18px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
}

@media (prefers-reduced-motion: reduce) {
    .ring-value {
        transition: none;
    }
}
</style>
