<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

/** A whole number with −/+ buttons; the value can still be typed. */
const props = withDefaults(
    defineProps<{
        modelValue: number
        label: string
        min?: number
        max?: number
        step?: number
        disabled?: boolean
        hideLabel?: boolean
    }>(),
    { min: -Infinity, max: Infinity, step: 1 },
)
const emit = defineEmits<{ 'update:modelValue': [value: number] }>()
const { t } = useI18n()
const current = computed(() => (Number.isFinite(props.modelValue) ? props.modelValue : 0))

function set(value: number) {
    if (!Number.isFinite(value) || !Number.isInteger(value)) return
    emit('update:modelValue', Math.max(props.min, Math.min(props.max, value)))
}

function restore(event: Event) {
    ;(event.target as HTMLInputElement).value = String(current.value)
}
</script>

<template>
    <div class="fieldset min-w-0">
        <span v-if="!hideLabel" class="truncate" :title="label">{{ label }}</span>
        <div class="join">
            <button
                type="button"
                class="btn btn-sm btn-square join-item"
                :disabled="disabled || current <= min"
                :aria-label="t('graphicsEditor.decrease', { label })"
                @click="set(current - step)"
            >
                <i class="bi-dash-lg" aria-hidden="true" />
            </button>
            <input
                type="number"
                class="input input-sm join-item w-16 text-center tabular-nums"
                :min="Number.isFinite(min) ? min : undefined"
                :max="Number.isFinite(max) ? max : undefined"
                step="1"
                :value="current"
                :disabled="disabled"
                :aria-label="label"
                @input="set(($event.target as HTMLInputElement).valueAsNumber)"
                @blur="restore"
            />
            <button
                type="button"
                class="btn btn-sm btn-square join-item"
                :disabled="disabled || current >= max"
                :aria-label="t('graphicsEditor.increase', { label })"
                @click="set(current + step)"
            >
                <i class="bi-plus-lg" aria-hidden="true" />
            </button>
        </div>
    </div>
</template>
