<script setup lang="ts">
import { nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'

const props = withDefaults(
    defineProps<{
        value: string
        /** What is edited, for screen readers and the tooltip, e.g. "Nome da playlist". */
        label: string
        maxlength?: number
        /** Classes of the text and the input, so both look alike. */
        textClass?: string
    }>(),
    { maxlength: 120, textClass: '' },
)

const emit = defineEmits<{ save: [value: string] }>()

const { t } = useI18n()
const editing = ref(false)
const draft = ref('')
const input = ref<HTMLInputElement>()

async function start() {
    draft.value = props.value
    editing.value = true

    await nextTick()
    input.value?.focus()
    input.value?.select()
}

function finish(save: boolean) {
    if (!editing.value) return

    editing.value = false

    const value = draft.value.trim()

    if (save && value && value !== props.value) emit('save', value)
}

defineExpose({ start })
</script>
<template>
    <input
        v-if="editing"
        ref="input"
        v-model="draft"
        type="text"
        class="input input-sm min-w-0 px-1"
        :class="textClass"
        :maxlength="maxlength"
        :aria-label="label"
        @keydown.enter.prevent="finish(true)"
        @keydown.esc.stop.prevent="finish(false)"
        @blur="finish(true)"
    />
    <button
        v-else
        type="button"
        class="group inline-flex min-w-0 cursor-text items-center gap-1.5 rounded px-1 text-left hover:bg-base-content/10"
        :title="t('inlineEdit.rename', { label })"
        :aria-label="`${value} – ${t('inlineEdit.rename', { label })}`"
        @click="start"
    >
        <span class="truncate" :class="textClass">{{ value }}</span>
        <i
            class="bi-pencil shrink-0 text-xs text-base-content/50 opacity-60 group-hover:opacity-100"
            aria-hidden="true"
        />
    </button>
</template>
