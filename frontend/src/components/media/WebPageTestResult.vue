<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{
    result: WebPageTest
    name: string
}>()

const { t } = useI18n()
</script>

<template>
    <div>
        <div role="status" class="alert text-black!" :class="result.success ? 'alert-success' : 'alert-error'">
            <i :class="result.success ? 'bi-check-circle' : 'bi-exclamation-triangle'" aria-hidden="true" />
            <span v-if="result.success">{{ t('web.testSuccess') }}</span>
            <span v-else-if="result.failed_step">
                {{ t('web.testFailedStep', { step: result.failed_step, error: result.error ?? '' }) }}
            </span>
            <span v-else>{{ t('web.testFailed', { error: result.error ?? '' }) }}</span>
        </div>
        <img
            v-if="result.screenshot"
            :src="`data:image/jpeg;base64,${result.screenshot}`"
            :alt="t('web.screenshotOf', { name })"
            class="mt-3 w-full aspect-video object-contain rounded border border-base-content/30 bg-black"
        />
    </div>
</template>
