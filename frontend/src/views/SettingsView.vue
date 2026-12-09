<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { RouterView } from 'vue-router'

import SectionLayout, { type SectionGroup } from '@/components/SectionLayout.vue'

import { useAuth } from '@/stores/auth'

const { t } = useI18n()
const authStore = useAuth()

useHead({
    title: computed(() => t('nav.system')),
})

const groups = computed<SectionGroup[]>(() => {
    const result: SectionGroup[] = [
        {
            label: t('settings.personal'),
            items: [
                { name: 'settings-account', label: t('settings.account'), icon: 'bi-person' },
                { name: 'settings-appearance', label: t('settings.appearance'), icon: 'bi-translate' },
            ].map((item) => ({ ...item, to: { name: item.name } })),
        },
    ]

    if (authStore.role === 'global_admin') {
        result.push({
            label: t('settings.administration'),
            items: [
                { name: 'settings-channels', label: t('nav.channels'), icon: 'bi-broadcast' },
                { name: 'settings-users', label: t('settings.users'), icon: 'bi-people' },
                { name: 'settings-notifications', label: t('settings.notifications'), icon: 'bi-envelope' },
                { name: 'settings-ai', label: t('ai.title'), icon: 'bi-stars' },
            ].map((item) => ({ ...item, to: { name: item.name } })),
        })
    }

    result.push({
        label: t('settings.server'),
        items: [
            {
                name: 'settings-status',
                to: { name: 'settings-status' },
                label: t('settings.status'),
                icon: 'bi-speedometer2',
            },
        ],
    })

    return result
})
</script>
<template>
    <SectionLayout :title="t('nav.system')" :context="t('settings.context')" :groups="groups">
        <RouterView />
    </SectionLayout>
</template>
