<script setup lang="ts">
withDefaults(defineProps<{ tone?: 'info' | 'warning' }>(), { tone: 'info' })
</script>
<template>
    <!-- Why a field is disabled or what it does in the current setup. -->
    <p
        class="mt-1 flex items-start gap-1.5 text-xs"
        :class="tone === 'warning' ? 'text-warning' : 'text-base-content/70'"
    >
        <i
            :class="tone === 'warning' ? 'bi-exclamation-triangle-fill' : 'bi-info-circle'"
            class="mt-px shrink-0"
            aria-hidden="true"
        />
        <span><slot /></span>
    </p>
</template>
