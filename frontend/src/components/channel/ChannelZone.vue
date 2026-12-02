<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { useIntervalFn } from '@vueuse/core'

import { browserZone, differsFromBrowser, zoneLabel, zoneOffset, zoneTime } from '@/composables/channelZone'

const props = withDefaults(
    defineProps<{
        /** IANA name of the channel timezone. */
        zone?: string | null
        /** Show the current time of the channel. */
        time?: boolean
        /** Say in words when the channel clock differs from the browser. */
        warn?: boolean
    }>(),
    { zone: 'UTC', time: false, warn: true },
)

const { t, locale } = useI18n()
// The time of day is shown to the minute; a coarse tick keeps it current.
const now = shallowRef(new Date())

useIntervalFn(() => (now.value = new Date()), 30_000)

const zone = computed(() => props.zone || 'UTC')
const label = computed(() => zoneLabel(zone.value, now.value))
const clock = computed(() => zoneTime(zone.value, locale.value, now.value))
const differs = computed(() => differsFromBrowser(zone.value, now.value))
const title = computed(() => {
    const browser = browserZone()

    return t(differs.value ? 'zone.tooltipDiffers' : 'zone.tooltipSame', {
        zone: zone.value,
        offset: zoneOffset(zone.value, now.value),
        browser,
        browserOffset: zoneOffset(browser, now.value),
    })
})
</script>
<template>
    <span class="inline-flex min-w-0 items-center gap-1 whitespace-nowrap" :title="title">
        <i class="bi-globe-americas shrink-0" aria-hidden="true" />
        <span class="sr-only">{{ t('zone.channel') }}:</span>
        <span class="truncate">{{ label }}</span>
        <span v-if="time" class="tabular-nums">· {{ clock }}</span>
        <span v-if="warn && differs" class="font-semibold text-warning">· {{ t('zone.differs') }}</span>
    </span>
</template>
