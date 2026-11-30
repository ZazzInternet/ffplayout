<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { RouterView } from 'vue-router'

import SectionLayout, { type SectionGroup } from '@/components/SectionLayout.vue'

import { useConfig } from '@/stores/config'

const { t } = useI18n()
const configStore = useConfig()

const channelName = computed(() => configStore.channels[configStore.i]?.name ?? '')

useHead({
    title: computed(() => `${t('nav.channelSettings')} · ${channelName.value}`),
})

const groups = computed<SectionGroup[]>(() => [
    {
        items: [
            { name: 'configure-channel', label: t('config.channel'), icon: 'bi-broadcast-pin' },
            { name: 'configure-general', label: t('nav.playout'), icon: 'bi-sliders' },
            { name: 'configure-ingest', label: t('config.ingest'), icon: 'bi-box-arrow-in-right' },
            { name: 'configure-audio', label: t('config.audio'), icon: 'bi-volume-up' },
            { name: 'configure-recording', label: t('config.recording'), icon: 'bi-record-circle' },
            { name: 'configure-outputs', label: t('config.outputs'), icon: 'bi-box-arrow-up-right' },
        ].map((item) => ({ ...item, to: { name: item.name } })),
    },
])
</script>
<template>
    <SectionLayout :title="t('nav.channelSettings')" :context="channelName" :groups="groups">
        <RouterView />
    </SectionLayout>
</template>
