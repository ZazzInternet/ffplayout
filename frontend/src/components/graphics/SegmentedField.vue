<script setup lang="ts" generic="T extends string | number | boolean">
/** A small group of mutually exclusive buttons, used instead of a select. */
defineProps<{
    modelValue: T | undefined
    label: string
    options: readonly { value: T; label: string; icon?: string; title?: string }[]
    disabled?: boolean
    hideLabel?: boolean
    /** Show only the icons; labels stay available to assistive technology and as tooltips. */
    compact?: boolean
}>()
const emit = defineEmits<{ 'update:modelValue': [value: T] }>()
</script>

<template>
    <div class="fieldset min-w-0">
        <span v-if="!hideLabel">{{ label }}</span>
        <div class="flex flex-wrap gap-1" role="radiogroup" :aria-label="label">
            <button
                v-for="option in options"
                :key="String(option.value)"
                type="button"
                role="radio"
                class="btn btn-sm"
                :class="option.value === modelValue ? 'btn-primary' : 'btn-outline border-base-content/30'"
                :aria-checked="option.value === modelValue"
                :aria-label="compact ? option.label : undefined"
                :title="option.title ?? (compact ? option.label : undefined)"
                :disabled="disabled"
                @click="option.value !== modelValue && emit('update:modelValue', option.value)"
            >
                <i v-if="option.icon" :class="option.icon" aria-hidden="true" />
                <span v-if="!compact">{{ option.label }}</span>
            </button>
        </div>
    </div>
</template>
