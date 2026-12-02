<script setup lang="ts">
import { onBeforeUnmount, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { useModalFocus } from '@/composables/useModalFocus'

const { t } = useI18n()

const props = defineProps({
    title: {
        type: String,
        default: '',
    },
    text: {
        type: String,
        default: '',
    },
    modalAction: {
        type: Function,
        default() {
            return ''
        },
    },
    show: {
        type: Boolean,
        default: false,
    },
    confirmDisabled: {
        type: Boolean,
        default: false,
    },
    hideButtons: {
        type: Boolean,
        default: false,
    },
    /** Text of the confirm button; a verb says more than "OK". */
    confirmLabel: {
        type: String,
        default: '',
    },
    /** `danger` for actions that delete or cannot be undone. */
    variant: {
        type: String as () => 'primary' | 'danger',
        default: 'primary',
    },
})

const titleId = useId()
const dialog = ref<HTMLElement>()

useModalFocus(
    () => props.show,
    dialog,
    () => props.modalAction(false),
)

watch(
    () => props.show,
    (show) => {
        document.body.style.overflow = show ? 'hidden' : ''
    },
    { immediate: true },
)

onBeforeUnmount(() => {
    if (props.show) {
        document.body.style.overflow = ''
    }
})
</script>
<template>
    <div v-if="show" class="z-50 fixed inset-0 flex justify-center bg-black/30 overflow-auto py-5">
        <div
            ref="dialog"
            tabindex="-1"
            class="flex flex-col bg-base-100 min-w-82.5 w-auto max-w-[90%] rounded-md p-5 shadow-xl my-auto outline-none"
            role="dialog"
            aria-modal="true"
            :aria-labelledby="titleId"
        >
            <div class="inline-block">
                <div class="flex gap-2">
                    <div :id="titleId" class="font-bold text-lg truncate flex-1 w-0">{{ title }}</div>
                    <button
                        v-if="hideButtons"
                        class="btn btn-sm w-8 h-8 rounded-full"
                        :title="t('close')"
                        :aria-label="t('close')"
                        @click="modalAction(false)"
                    >
                        <i class="bi bi-x-lg" aria-hidden="true" />
                    </button>
                </div>

                <div class="grow mt-3">
                    <slot>
                        <div class="whitespace-pre-line wrap-break-word">{{ text }}</div>
                    </slot>
                </div>
            </div>

            <div v-if="!hideButtons" class="flex justify-end gap-2 mt-4">
                <button type="button" class="btn btn-sm btn-ghost" @click="modalAction(false)">
                    {{ t('cancel') }}
                </button>
                <button
                    type="button"
                    class="btn btn-sm"
                    :class="variant === 'danger' ? 'btn-error' : 'btn-primary'"
                    :disabled="confirmDisabled"
                    @click="modalAction(true)"
                >
                    {{ confirmLabel || t('ok') }}
                </button>
            </div>
        </div>
    </div>
</template>
