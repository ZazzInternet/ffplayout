<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { RouterView, useRoute } from 'vue-router'

import SectionLayout, { type SectionGroup } from '@/components/SectionLayout.vue'

import { useConfig } from '@/stores/config'

const { t } = useI18n()
const route = useRoute()
const configStore = useConfig()

const tabs = [
    { name: 'graphics-live', icon: 'bi-layers' },
    { name: 'graphics-text', icon: 'bi-fonts' },
    { name: 'graphics-logo', icon: 'bi-badge-tm' },
    { name: 'graphics-settings', icon: 'bi-gear' },
] as const

const activeTab = computed(() => tabs.find((tab) => tab.name === route.name) ?? tabs[0])
const title = computed(() => t(`graphicsPage.tabs.${activeTab.value.name}`))
const channelName = computed(() => configStore.channels[configStore.i]?.name ?? '')

useHead({
    title: computed(() =>
        activeTab.value.name === 'graphics-live' ? title.value : `${t('graphicsPage.title')} · ${title.value}`,
    ),
})

const groups = computed<SectionGroup[]>(() => [
    {
        items: tabs.map((tab) => ({
            name: tab.name,
            to: { name: tab.name },
            label: t(`graphicsPage.tabs.${tab.name}`),
            icon: tab.icon,
        })),
    },
])
</script>
<template>
    <SectionLayout :title="t('graphicsPage.title')" :context="channelName" :groups="groups">
        <h1 class="page-title mb-4">{{ title }}</h1>
        <RouterView />
    </SectionLayout>
</template>
