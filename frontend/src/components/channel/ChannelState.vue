<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import type { ChannelState } from '@/stores/channelStatus'

const props = defineProps<{
    state?: ChannelState
    /** Shows only the dot; the state is still announced to screen readers. */
    dotOnly?: boolean
}>()

const { t } = useI18n()

const label = computed(() => (props.state ? t(`channelState.${props.state}`) : t('channelState.loading')))
</script>
<template>
    <span class="channel-state" :class="[`is-${state ?? 'loading'}`, { 'is-badge': !dotOnly }]" :title="label">
        <span class="channel-state-dot" aria-hidden="true" />
        <span :class="{ 'sr-only': dotOnly }">{{ label }}</span>
    </span>
</template>
<style scoped>
.channel-state {
    --state-color: color-mix(in oklab, var(--color-base-content) 35%, transparent);
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    flex: none;
    white-space: nowrap;
}

.channel-state.is-badge {
    padding: 0.125rem 0.5rem;
    border-radius: 999px;
    background: color-mix(in oklab, var(--state-color) 16%, transparent);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
    line-height: 1.25rem;
}

.channel-state-dot {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 999px;
    background: var(--state-color);
}

.is-onair {
    --state-color: var(--color-success);
}

.is-live {
    --state-color: var(--color-error);
}

.is-unknown {
    --state-color: var(--color-warning);
}

.is-onair .channel-state-dot,
.is-live .channel-state-dot {
    box-shadow: 0 0 0 3px color-mix(in oklab, var(--state-color) 25%, transparent);
}
</style>
