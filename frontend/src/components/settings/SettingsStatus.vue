<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import ServerOverview from '@/components/system/ServerOverview.vue'

import { useConfig } from '@/stores/config'

const { t } = useI18n()
const configStore = useConfig()
</script>
<template>
    <div class="w-full max-w-300">
        <h1 class="page-title">{{ t('settings.status') }}</h1>
        <p class="page-lead">{{ t('settings.statusHelp') }}</p>

        <ServerOverview v-if="configStore.channels.length > 0" class="mt-6" detailed />
    </div>
</template>
