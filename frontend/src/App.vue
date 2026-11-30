<script setup lang="ts">
import { computed, onBeforeMount } from 'vue'
import { RouterView, useRoute } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'

import { usePreferences } from '@/composables/usePreferences'
import { useIndex } from '@/stores/index'

import AlertMsg from '@/components/utils/AlertMsg.vue'
import AppHeader from '@/components/AppHeader.vue'

const { locale } = useI18n()
const indexStore = useIndex()
const route = useRoute()
const { theme, setTheme } = usePreferences()

const darkThemeMq = window.matchMedia('(prefers-color-scheme: dark)')

onBeforeMount(() => {
    setTheme(theme.value)

    darkThemeMq.addEventListener('change', () => {
        // An explicit choice wins over the system setting.
        if (theme.value === 'system') setTheme('system')
    })

    window.addEventListener('storage', (e) => {
        if (e.key === 'theme') {
            setTheme(e.newValue === 'dark' || e.newValue === 'light' ? e.newValue : 'system')
        }
    })
})

useHead({
    htmlAttrs: {
        lang: computed(() => locale.value),
        'data-theme': computed(() => (indexStore.darkMode ? 'ffp-dark' : 'ffp-light')),
    },
})

const showHeader = computed(() => route.meta.showHeader === true)
const mainClass = computed(() => (showHeader.value ? 'h-[calc(100%-52px)]' : 'h-full'))
</script>
<template>
    <div class="min-h-screen bg-base-200">
        <a v-if="showHeader" href="#main" class="skip-link">{{ $t('nav.skip') }}</a>

        <div v-if="showHeader" class="sticky top-0 z-30">
            <AppHeader />
        </div>

        <main id="main" :class="mainClass">
            <RouterView />
        </main>

        <AlertMsg />
    </div>
</template>
