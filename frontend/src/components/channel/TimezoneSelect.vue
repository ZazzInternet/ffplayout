<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { useIntervalFn } from '@vueuse/core'

import { browserZone, differsFromBrowser, zoneOffset, zoneOffsetMinutes, zoneTime } from '@/composables/channelZone'

const model = defineModel<string | undefined>()

defineProps<{
    /** Classes of the select element. */
    selectClass?: string
}>()

const emit = defineEmits<{ change: [] }>()

const { t, locale } = useI18n()
// The time of day is shown to the minute; a coarse tick keeps it current.
const now = shallowRef(new Date())

useIntervalFn(() => (now.value = new Date()), 30_000)
const browser = browserZone()

/** All zones with their offset, the browser zone first, then by offset. */
const options = computed(() => {
    const zones = new Set(Intl.supportedValuesOf('timeZone'))

    // A stored alias such as "Etc/UTC" is not always listed by the browser.
    for (const zone of [model.value, browser]) {
        if (zone) zones.add(zone)
    }

    const at = new Date()
    const list = [...zones].map((zone) => ({
        zone,
        minutes: zoneOffsetMinutes(zone, at) ?? 0,
        text: `${zone.replace(/_/g, ' ')} (${zoneOffset(zone, at)})`,
    }))

    list.sort((a, b) => a.minutes - b.minutes || a.zone.localeCompare(b.zone))

    const own = list.find((item) => item.zone === browser)

    return { own, others: list.filter((item) => item.zone !== browser) }
})

const clock = computed(() => (model.value ? zoneTime(model.value, locale.value, now.value) : ''))
const differs = computed(() => Boolean(model.value) && differsFromBrowser(model.value!, now.value, browser))
</script>
<template>
    <div class="flex flex-col gap-1">
        <select v-model="model" :class="selectClass ?? 'select w-full'" @change="emit('change')">
            <optgroup v-if="options.own" :label="t('zone.yourBrowser')">
                <option :value="options.own.zone">{{ options.own.text }}</option>
            </optgroup>
            <optgroup :label="t('zone.all')">
                <option v-for="item in options.others" :key="item.zone" :value="item.zone">{{ item.text }}</option>
            </optgroup>
        </select>
        <span class="text-xs text-base-content/70">
            <template v-if="clock">{{ t('zone.nowThere', { time: clock }) }}</template>
            <template v-if="differs">
                · <span class="text-warning">{{ t('zone.notBrowser', { zone: browser }) }}</span>
            </template>
            <span class="block">{{ t('zone.help') }}</span>
        </span>
    </div>
</template>
