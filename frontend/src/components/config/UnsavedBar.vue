<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{
    dirty: boolean
    saving?: boolean
    /** The save restarts the channel; said before it happens. */
    restartHint?: string
    disabled?: boolean
    /** Why the last save failed. */
    error?: string
}>()

const emit = defineEmits<{ save: []; discard: [] }>()

const { t } = useI18n()

/**
 * Inside a form the button submits it, so the browser checks required
 * fields first and the form saves; outside a form it asks to save.
 */
function saveOutsideForm(event: MouseEvent) {
    if ((event.currentTarget as HTMLButtonElement).form) return

    event.preventDefault()
    emit('save')
}

function discard() {
    if (window.confirm(t('config.discardQuestion'))) emit('discard')
}
</script>
<template>
    <!-- Stays in view at the bottom while a form has changes to save. -->
    <div
        class="sticky bottom-0 z-20 -mx-2 mt-6 flex flex-wrap items-center gap-2 border-t px-3 py-3 backdrop-blur"
        :class="dirty ? 'border-warning/50 bg-base-100/95' : 'border-base-content/15 bg-base-100/80'"
        role="status"
    >
        <template v-if="dirty">
            <span class="flex items-center gap-1.5 text-sm font-semibold text-warning">
                <i class="bi-exclamation-circle-fill" aria-hidden="true" />
                {{ t('config.unsavedHint') }}
            </span>
            <span v-if="restartHint" class="text-xs text-base-content/70">{{ restartHint }}</span>
        </template>
        <span v-else class="flex items-center gap-1.5 text-sm text-base-content/60">
            <i class="bi-check2-circle" aria-hidden="true" />
            {{ t('config.allSaved') }}
        </span>
        <span class="flex-1" />
        <p v-if="error" class="order-last flex w-full items-start gap-1.5 text-sm text-error" role="alert">
            <i class="bi-x-octagon-fill mt-0.5 shrink-0" aria-hidden="true" />
            <span>{{ t('config.saveFailed', { error }) }}</span>
        </p>
        <button v-if="dirty" type="button" class="btn btn-sm btn-ghost" :disabled="saving" @click="discard">
            <i class="bi-arrow-counterclockwise" aria-hidden="true" />
            {{ t('config.discard') }}
        </button>
        <button
            type="submit"
            class="btn btn-sm"
            :class="dirty ? 'btn-warning' : 'btn-outline'"
            :disabled="!dirty || saving || disabled"
            @click="saveOutsideForm"
        >
            <span v-if="saving" class="loading loading-spinner loading-xs" aria-hidden="true" />
            <i v-else class="bi-cloud-arrow-up-fill" aria-hidden="true" />
            {{ t('config.saveChanges') }}
        </button>
    </div>
</template>
