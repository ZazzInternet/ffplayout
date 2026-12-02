<script setup lang="ts">
import { computed, useId } from 'vue'

/** A range slider with a small numeric field for exact values. */
const props = withDefaults(
    defineProps<{
        modelValue: number
        label: string
        min?: number
        /** Upper end of the slider. */
        max?: number
        /** Upper limit of the numeric field when it may exceed the slider (omit for no limit). */
        hardMax?: number | null
        step?: number
        unit?: string
        /** The model is a 0..1 fraction shown as 0..100 %. */
        percent?: boolean
        disabled?: boolean
        hideLabel?: boolean
    }>(),
    { min: 0, max: 100, step: 1, unit: '', hardMax: undefined },
)
const emit = defineEmits<{ 'update:modelValue': [value: number] }>()
const id = useId()
const factor = computed(() => (props.percent ? 100 : 1))
const bounds = computed(() =>
    props.percent ? { min: 0, max: 100, step: 1 } : { min: props.min, max: props.max, step: props.step },
)
const limit = computed(() => (props.percent ? 100 : props.hardMax === undefined ? props.max : props.hardMax))
const suffix = computed(() => (props.percent ? '%' : props.unit))
const shown = computed(() => {
    const value = props.modelValue * factor.value
    if (!Number.isFinite(value)) return ''
    // Hide binary noise such as 0.30000000000000004 without losing typed precision.
    return String(Math.round(value * 1e6) / 1e6)
})

function commit(event: Event) {
    const input = event.target as HTMLInputElement
    const value = input.valueAsNumber
    if (!Number.isFinite(value) || value < bounds.value.min || (limit.value != null && value > limit.value)) return
    emit('update:modelValue', value / factor.value)
}

function restore(event: Event) {
    ;(event.target as HTMLInputElement).value = shown.value
}
</script>

<template>
    <div class="fieldset min-w-0">
        <label v-if="!hideLabel" :for="id" class="truncate" :title="label">{{ label }}</label>
        <div class="flex items-center gap-2 min-w-0">
            <input
                :id="id"
                type="range"
                class="range range-xs range-primary flex-1 min-w-0"
                :min="bounds.min"
                :max="bounds.max"
                :step="bounds.step"
                :value="shown"
                :disabled="disabled"
                :aria-label="label"
                :aria-valuetext="`${shown} ${suffix}`.trim()"
                @input="commit"
            />
            <label class="input input-sm w-24 shrink-0 gap-1 tabular-nums">
                <input
                    type="number"
                    class="slider-number min-w-0 text-end"
                    :min="bounds.min"
                    :max="limit ?? undefined"
                    step="any"
                    :value="shown"
                    :disabled="disabled"
                    :aria-label="label"
                    @input="commit"
                    @blur="restore"
                />
                <span v-if="suffix" class="label">{{ suffix }}</span>
            </label>
        </div>
    </div>
</template>

<style scoped>
/* The slider already steps the value; spin buttons would hide the digits. */
.slider-number {
    appearance: textfield;
    -moz-appearance: textfield;
}

.slider-number::-webkit-inner-spin-button,
.slider-number::-webkit-outer-spin-button {
    appearance: none;
    margin: 0;
}
</style>
