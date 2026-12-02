<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import SegmentedField from './SegmentedField.vue'
import StepperField from './StepperField.vue'

/** Once / N times / forever. Counts include the first play. */
const props = defineProps<{ modelValue: number | 'forever'; label: string; disabled?: boolean }>()
const emit = defineEmits<{ 'update:modelValue': [value: number | 'forever'] }>()
const { t } = useI18n()
const mode = computed(() => (props.modelValue === 'forever' ? 'forever' : props.modelValue === 1 ? 'once' : 'count'))
const options = computed(() => [
    { value: 'once' as const, label: t('graphicsEditor.once'), icon: 'bi-1-circle' },
    { value: 'count' as const, label: t('graphicsEditor.times'), icon: 'bi-arrow-repeat' },
    { value: 'forever' as const, label: t('graphicsEditor.forever'), icon: 'bi-infinity' },
])

function change(value: 'once' | 'count' | 'forever') {
    emit('update:modelValue', value === 'forever' ? 'forever' : value === 'once' ? 1 : 2)
}
</script>

<template>
    <div class="min-w-0">
        <SegmentedField
            :model-value="mode"
            :label="label"
            :options="options"
            :disabled="disabled"
            @update:model-value="change"
        />
        <StepperField
            v-if="mode === 'count'"
            class="mt-1"
            :model-value="modelValue as number"
            :label="`${label}: ${t('graphicsEditor.count')}`"
            hide-label
            :min="1"
            :max="4294967295"
            :disabled="disabled"
            @update:model-value="emit('update:modelValue', $event)"
        />
    </div>
</template>
