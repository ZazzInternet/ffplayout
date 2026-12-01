<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { useIndex } from '@/stores/index'
import { useConfig } from '@/stores/config'

const { t } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const logLevels = ['INFO', 'WARNING', 'ERROR']

async function onSubmitPlayout() {
    try {
        await configStore.setPlayoutConfig(configStore.playout, 'ingest')
        configStore.onetimeInfo = true

        indexStore.msgAlert('success', t('config.updatePlayoutSuccess'), 2)

        await configStore.getPlayoutConfig()
    } catch (error) {
        indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 3)
    }
}
</script>
<template>
    <div class="w-full max-w-4xl pb-10">
        <h1 class="page-title">{{ t('config.ingest') }}</h1>

        <div role="note" class="alert mt-6">
            <i class="bi-broadcast text-xl" aria-hidden="true" />
            <span>{{ t('ingest.movedHelp') }}</span>
            <RouterLink class="btn btn-sm btn-primary" :to="{ name: 'media', query: { section: 'ingest' } }">
                {{ t('ingest.openMedia') }}
            </RouterLink>
        </div>

        <form class="mt-6" @submit.prevent="onSubmitPlayout">
            <fieldset class="fieldset">
                <legend class="fieldset-legend">{{ t('config.ingestLogLevel') }}</legend>
                <select v-model="configStore.playout.logging.ingest_level" class="select select-sm w-full max-w-xs">
                    <option v-for="level in logLevels" :key="level" :value="level">{{ level }}</option>
                </select>
            </fieldset>
            <button class="btn btn-primary mt-5" type="submit">{{ t('config.save') }}</button>
        </form>
    </div>
</template>
